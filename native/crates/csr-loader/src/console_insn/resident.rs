//! Whether memory may be written, asked of the working set page by page
//! (`QueryWorkingSetEx`, no walk) before a `VirtualQuery` (csr; from larp).
//!
//! A `VirtualQuery` walks from the address to the end of its region, which in
//! the title's 0.3-2 GB blocks took 1-18 ms a question (measured in game,
//! i7-10700K), on the submitting thread, at every region a thread's
//! remembered regions had forgotten. These answers take microseconds. A page
//! with `PAGE_GUARD`, or not in the working set, or copy-on-write, is not
//! taken here: the caller then asks `VirtualQuery` as before, so the answer
//! never differs, only its cost. Asked only where an emulated zeroing loop
//! or `clzero` runs, which on an AMD processor never happens.

use windows_sys::Win32::System::ProcessStatus::{K32QueryWorkingSetEx, PSAPI_WORKING_SET_EX_INFORMATION};
use windows_sys::Win32::System::Threading::GetCurrentProcess;

use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

const PAGE: u64 = 0x1000;
/// Pages asked about at once.
const ASK: usize = 64;
/// Answers a remembered run gives before it is asked again (as a region's).
const USES: u32 = 4096;

thread_local! {
    /// The last run of resident, writable pages found (start, end, answers
    /// left). Kept apart from the thread's regions: a run is at most [`ASK`]
    /// pages, and a large zeroing loop walks many of them.
    static RUN: std::cell::Cell<(u64, u64, u32)> = const { std::cell::Cell::new((0, 0, 0)) };
}

/// Answers that gave a run (diagnostics).
pub(super) static ANSWERS: AtomicU64 = AtomicU64::new(0);
/// Answers that did not, so the caller asked `VirtualQuery` (diagnostics).
pub(super) static MISSES: AtomicU64 = AtomicU64::new(0);

/// The end of the run of resident, writable pages from `at`'s on, or None:
/// the caller then asks `VirtualQuery`.
pub(super) fn writable_end(at: u64) -> Option<u64> {
    let in_run = RUN.try_with(|r| {
        let (start, end, uses) = r.get();
        let inside = uses > 0 && start <= at && at < end;
        if inside {
            r.set((start, end, uses - 1));
        }
        inside.then_some(end)
    });
    if let Ok(Some(end)) = in_run {
        return Some(end);
    }
    let end = ask(at)?;
    let _ = RUN.try_with(|r| r.set((at & !(PAGE - 1), end, USES)));
    Some(end)
}

fn ask(at: u64) -> Option<u64> {
    let first = at & !(PAGE - 1);
    // SAFETY: plain data.
    let mut info: [PSAPI_WORKING_SET_EX_INFORMATION; ASK] = unsafe { std::mem::zeroed() };
    for (i, entry) in info.iter_mut().enumerate() {
        entry.VirtualAddress = first.wrapping_add(i as u64 * PAGE) as *mut _;
    }
    // SAFETY: `ASK` entries of the size given; our own process.
    let asked = unsafe { K32QueryWorkingSetEx(GetCurrentProcess(), info.as_mut_ptr().cast(), std::mem::size_of_val(&info) as u32) } != 0;
    let run = if asked {
        info.iter()
            // SAFETY: plain data the query filled in.
            .take_while(|entry| writable(unsafe { entry.VirtualAttributes.Flags } as u64))
            .count() as u64
    } else {
        0
    };
    let counter = if run > 0 { &ANSWERS } else { &MISSES };
    counter.fetch_add(1, Relaxed);
    (run > 0).then(|| first + run * PAGE)
}

/// Whether a `QueryWorkingSetEx` answer is a page in the working set (bit 0)
/// whose protection (bits 4-14) is read-write or execute-read-write, a
/// caching modifier aside.
fn writable(flags: u64) -> bool {
    const RW: u32 = 0x04;
    const ERW: u32 = 0x40;
    const NOCACHE_WRITECOMBINE: u32 = 0x200 | 0x400;
    let protect = ((flags >> 4) & 0x7ff) as u32 & !NOCACHE_WRITECOMBINE;
    flags & 1 != 0 && (protect == RW || protect == ERW)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_resident_read_write_pages_count() {
        assert!(writable(1 | 0x04 << 4));
        assert!(writable(1 | 0x40 << 4));
        assert!(writable(1 | (0x04 | 0x200) << 4));
        // Not resident; read-only; guard page; copy-on-write (left to VirtualQuery).
        assert!(!writable(0x04 << 4));
        assert!(!writable(1 | 0x02 << 4));
        assert!(!writable(1 | (0x04 | 0x100) << 4));
        assert!(!writable(1 | 0x08 << 4));
    }

    #[test]
    fn a_fresh_written_block_is_a_run() {
        let mut block = vec![1u8; 16 * PAGE as usize];
        block.iter_mut().step_by(PAGE as usize).for_each(|b| *b = 2);
        let at = (block.as_ptr() as u64).next_multiple_of(PAGE);
        let end = writable_end(at).expect("resident and writable");
        assert!(end > at && end <= at + ASK as u64 * PAGE);
        std::hint::black_box(&block);
    }
}
