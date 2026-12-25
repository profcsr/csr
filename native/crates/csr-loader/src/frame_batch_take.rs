//! csr: the title's take of a frame batch context waits for one to come back instead of breaking on an empty pool (build 1.0.2.1).
//! On by default; `LARP_FRAME_BATCH_GUARD=0` leaves the break.
//!
//! Each parallel batch of the title's job graph takes a context from a small fixed pool (three) in `+0x8f65b0`, which pops the pool's
//! lock-free free list and, when the list reads empty, jumps to an `int3` at `+0x8f67e7` (fatal without a debugger). The console's timing
//! never gets there; a batch begun in a hitch (a screen share, a long load on another thread) can find the pool empty while the contexts
//! held come back within a few milliseconds.
//!
//! The crash handler acts only on that one breakpoint: its address, the empty index in `eax`, and `rsi` as the take sets it before its
//! test (which tells it from the take's other jump to the same `int3`, with `rsi` 0). It waits 1 ms at a time, at most [`WAIT_MOST`],
//! for a context to come back, then resumes the take at its test (`+0x8f6607`), which loads the pool and its head again: the title's own
//! `lock cmpxchg` decides which take gets the context, so two takes waiting at once cannot both have it. None back in time, or any other
//! exception: the search goes on exactly as without the guard. Nothing is written to the title's code; its 22 test bytes and the `int3`
//! are compared when the title is mapped ([`wait_for_contexts`]), and the guard stays out if any differs.
//!
//! Lineage: larp (`crates/larp-loader/src/frame_batch_take.rs`, larp-amd picks155x, its `LARP_FRAME_BATCH_GUARD`), ported there from
//! larpcity forge bfed0eb955 for larpcity/larp#2989; GPL-3.0-or-later. Written anew for csr's crash handler, with larp's tests.

use crate::crash::diagnostic_read;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::{EXCEPTION_BREAKPOINT, GetLastError, SetLastError};
use windows_sys::Win32::System::Diagnostics::Debug::{CONTEXT, EXCEPTION_RECORD};

/// How long a take that found the pool empty waits for a context: one comes back within a few milliseconds in play, so one not back
/// by then is not coming.
pub(crate) const WAIT_MOST: Duration = Duration::from_secs(5);

/// The image's pointer to the pool (8-byte aligned), and in the pool its free list's head: the first free context's index in the
/// [`FREE_INDEX`] bits, [`FREE_NONE`] there when none is free.
const POOL: usize = 0x99a_ad38;
const FREE_HEAD: usize = 0x20;
const FREE_INDEX: u64 = 0x1_ffff;
const FREE_NONE: u64 = 0x1_fffe;
/// The take's test of the head: `mov rcx, [rip+0x90b472a]` (the pool); `mov rax, [rcx+20h]`; `cmp eax, 1fffeh`; `je +0x8f67e7`. Between
/// it and the `int3` only `rcx` and `rax` change.
const RETEST: usize = 0x8f_6607;
const RETEST_CODE: [u8; 22] =
    [0x48, 0x8b, 0x0d, 0x2a, 0x47, 0x0b, 0x09, 0x48, 0x8b, 0x41, 0x20, 0x3d, 0xfe, 0xff, 0x01, 0x00, 0x0f, 0x84, 0xca, 0x01, 0x00, 0x00];
/// The `int3` (padding after the take's tail jump), and `rsi` on the way from the test (`movabs rsi, 0xffffffff00000000` at
/// `+0x8f65d6`).
const BREAKS: usize = 0x8f_67e7;
const EMPTY_RSI: u64 = 0xffff_ffff_0000_0000;

/// Where the take breaks and how to send it back, as addresses in the mapped image.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct EmptyTake {
    pool: usize,
    breaks: usize,
    retest: usize,
}

impl EmptyTake {
    fn at(base: usize) -> Option<Self> {
        Some(Self { pool: base.checked_add(POOL)?, breaks: base.checked_add(BREAKS)?, retest: base.checked_add(RETEST)? })
    }

    /// Whether a breakpoint at `at` (reported at the `int3` or just past it) with these registers is the empty pool's. The index bits
    /// only are compared where the title compares all of `eax`: at the `int3` the title's own `je` has proved the equality, and while
    /// waiting a misread costs a wait at most, never a wrong take.
    fn is_empty_take(&self, at: usize, rax: u64, rsi: u64) -> bool {
        (at == self.breaks || at == self.breaks + 1) && rax & FREE_INDEX == FREE_NONE && rsi == EMPTY_RSI
    }

    /// Whether the pool's free list holds a context, `read_u64` reading an aligned word anew (Acquire) or saying it cannot.
    fn free(&self, read_u64: &impl Fn(usize) -> Option<u64>) -> bool {
        let Some(pool) = read_u64(self.pool).filter(|&p| p != 0) else {
            return false;
        };
        usize::try_from(pool)
            .ok()
            .and_then(|p| p.checked_add(FREE_HEAD))
            .and_then(read_u64)
            .is_some_and(|head| head & FREE_INDEX != FREE_NONE)
    }
}

/// Whether the take's test and its `int3` are what this guard relies on.
fn code_matches(test: &[u8], int3: u8) -> bool {
    test == RETEST_CODE && int3 == 0xcc
}

/// Waits while `free` says no context is free, 1 ms at a time, for at most `most`: how long it waited and whether one came back.
fn wait_for_free(free: impl Fn() -> bool, most: Duration) -> (Duration, bool) {
    let start = Instant::now();
    loop {
        if free() {
            return (start.elapsed(), true);
        }
        let waited = start.elapsed();
        if waited >= most {
            return (waited, false);
        }
        std::thread::sleep(Duration::from_millis(1));
    }
}

/// Where the title is mapped, its code as this guard relies on; nought: the take breaks as without it.
static TITLE: AtomicUsize = AtomicUsize::new(0);
/// Empty takes that got a context back, and that timed out.
static RECOVERED: AtomicU64 = AtomicU64::new(0);
static TIMED_OUT: AtomicU64 = AtomicU64::new(0);

/// The live pool's words: the pool's pointer, once made, stays committed (the title never frees it), and so does the pool.
fn live_u64(at: usize) -> Option<u64> {
    if at < 0x1_0000 || at % 8 != 0 {
        return None;
    }
    // SAFETY: an aligned word of the title's pool or its pointer, which stay committed once made (see above); read as the title's own
    // `lock cmpxchg` writes it.
    Some(unsafe { (*(at as *const AtomicU64)).load(Ordering::Acquire) })
}

/// Whether `LARP_FRAME_BATCH_GUARD` (its value) leaves the break: an off word.
fn off(value: Option<&std::ffi::OsStr>) -> bool {
    value.is_some_and(|v| matches!(v.to_string_lossy().trim().to_ascii_lowercase().as_str(), "0" | "off" | "false" | "no"))
}

/// Has the take wait for a context in the title mapped at `base` (before any of it runs), if its code is the build's at every byte this
/// relies on; whether it does.
pub(crate) fn wait_for_contexts(base: usize) -> bool {
    let on = !off(std::env::var_os("LARP_FRAME_BATCH_GUARD").as_deref()) && fits(base, &diagnostic_read);
    TITLE.store(if on { base } else { 0 }, Ordering::Relaxed);
    on
}

fn fits(base: usize, read: &impl Fn(usize, &mut [u8]) -> bool) -> bool {
    let (mut test, mut int3) = ([0u8; RETEST_CODE.len()], [0u8; 1]);
    base != 0
        && base.checked_add(RETEST).is_some_and(|at| read(at, &mut test))
        && base.checked_add(BREAKS).is_some_and(|at| read(at, &mut int3))
        && code_matches(&test, int3[0])
}

/// The calling thread's last error, put back when dropped: the sleep and the log lines run between title instructions and must not
/// change what the title or the next handler sees.
struct LastErrorOnExit(u32);

impl Drop for LastErrorOnExit {
    fn drop(&mut self) {
        // SAFETY: the value read on this thread, put back on it.
        unsafe { SetLastError(self.0) };
    }
}

/// For the crash handler: an empty pool's take that got a context back within [`WAIT_MOST`] (`true`: go on at its test).
pub(crate) fn recover(record: &EXCEPTION_RECORD, ctx: &mut CONTEXT) -> bool {
    let base = TITLE.load(Ordering::Relaxed);
    let Some(take) = (base != 0).then(|| EmptyTake::at(base)).flatten() else {
        return false;
    };
    recover_for(&take, record, ctx, WAIT_MOST, &live_u64)
}

fn recover_for(take: &EmptyTake, record: &EXCEPTION_RECORD, ctx: &mut CONTEXT, most: Duration, read_u64: &impl Fn(usize) -> Option<u64>) -> bool {
    if record.ExceptionCode != EXCEPTION_BREAKPOINT || !take.is_empty_take(record.ExceptionAddress as usize, ctx.Rax, ctx.Rsi) {
        return false;
    }
    // SAFETY: plain read of this thread's own value.
    let _last_error = LastErrorOnExit(unsafe { GetLastError() });
    let (waited, came_back) = wait_for_free(|| take.free(read_u64), most);
    if !came_back {
        let n = TIMED_OUT.fetch_add(1, Ordering::Relaxed) + 1;
        tracing::error!(
            "frame batch pool: no context came back in {} ms; the title breaks at title+{BREAKS:#x} ({n} so far; LARP_FRAME_BATCH_GUARD)",
            most.as_millis()
        );
        return false;
    }
    let n = RECOVERED.fetch_add(1, Ordering::Relaxed) + 1;
    if n.is_power_of_two() {
        tracing::warn!(
            "frame batch pool: a take that found it empty got a context back after {} us and the game goes on ({n} so far; said at the \
             1st, 2nd, 4th... time; LARP_FRAME_BATCH_GUARD=0 leaves the break)",
            waited.as_micros()
        );
    }
    ctx.Rip = take.retest as u64;
    true
}

/// Takes that found the pool empty and got a context, and those that timed out, since the start.
pub(crate) fn counts() -> (u64, u64) {
    (RECOVERED.load(Ordering::Relaxed), TIMED_OUT.load(Ordering::Relaxed))
}

#[cfg(test)]
mod tests {
    use super::*;

    const BASE: usize = 0x7ff6_0000_0000;
    const RSI: u64 = EMPTY_RSI;

    fn take() -> EmptyTake {
        EmptyTake::at(BASE).unwrap()
    }

    /// A pool pointer at the image's slot and the pool's head, as `read_u64` sees them.
    fn pool(head: &AtomicU64) -> impl Fn(usize) -> Option<u64> + '_ {
        const AT: usize = 0x1000_0000;
        move |at| match at {
            a if a == BASE + POOL => Some(AT as u64),
            a if a == AT + FREE_HEAD => Some(head.load(Ordering::Acquire)),
            _ => None,
        }
    }

    #[test]
    fn only_the_empty_takes_own_breakpoint_counts() {
        let t = take();
        let at = BASE + BREAKS;
        assert!(t.is_empty_take(at, FREE_NONE, RSI));
        assert!(t.is_empty_take(at + 1, 0xabcd_0000_0000 | FREE_NONE, RSI), "past the int3, high bits of rax ignored");
        assert!(!t.is_empty_take(at - 1, FREE_NONE, RSI));
        assert!(!t.is_empty_take(at + 2, FREE_NONE, RSI));
        assert!(!t.is_empty_take(at, 5, RSI), "a context is free");
        assert!(!t.is_empty_take(at, FREE_NONE, 0), "the take's other jump to the int3");
    }

    #[test]
    fn the_code_must_match_before_anything_goes_in() {
        assert!(code_matches(&RETEST_CODE, 0xcc));
        assert!(!code_matches(&RETEST_CODE, 0x90));
        for i in 0..RETEST_CODE.len() {
            let mut other = RETEST_CODE;
            other[i] ^= 0xff;
            assert!(!code_matches(&other, 0xcc), "{i}");
        }
        assert!(!code_matches(&RETEST_CODE[..21], 0xcc));
        // The test's load is of the pool's pointer: rip after the 7-byte load plus its displacement.
        let disp = i32::from_le_bytes(RETEST_CODE[3..7].try_into().unwrap());
        assert_eq!(RETEST + 7 + disp as usize, POOL);
        // And its `je` lands on the int3.
        let je = i32::from_le_bytes(RETEST_CODE[18..22].try_into().unwrap());
        assert_eq!(RETEST + 22 + je as usize, BREAKS);
    }

    #[test]
    fn fits_reads_the_test_and_the_int3() {
        let read = |int3: u8| {
            move |at: usize, buf: &mut [u8]| {
                if at == BASE + RETEST && buf.len() == RETEST_CODE.len() {
                    buf.copy_from_slice(&RETEST_CODE);
                    true
                } else if at == BASE + BREAKS && buf.len() == 1 {
                    buf[0] = int3;
                    true
                } else {
                    false
                }
            }
        };
        assert!(fits(BASE, &read(0xcc)));
        assert!(!fits(BASE, &read(0x90)));
        assert!(!fits(0, &read(0xcc)));
        assert!(!fits(BASE, &|_: usize, _: &mut [u8]| false));
    }

    #[test]
    fn a_free_list_is_seen_empty_or_not() {
        let head = AtomicU64::new(FREE_NONE);
        let t = take();
        assert!(!t.free(&|_| Some(0)), "no pool yet");
        assert!(!t.free(&pool(&head)));
        head.store(1, Ordering::Release);
        assert!(t.free(&pool(&head)));
        head.store(0xffff_0000_0000 | FREE_NONE, Ordering::Release);
        assert!(!t.free(&pool(&head)), "only the index bits count");
    }

    #[test]
    fn waiting_ends_when_a_context_comes_back_or_the_time_is_spent() {
        let came = AtomicU64::new(0);
        let (_, ok) = wait_for_free(|| came.fetch_add(1, Ordering::Relaxed) >= 3, Duration::from_secs(5));
        assert!(ok);
        assert!(came.load(Ordering::Relaxed) >= 4);
        let (waited, ok) = wait_for_free(|| false, Duration::from_millis(20));
        assert!(!ok && waited >= Duration::from_millis(20));
    }

    /// Runs the guard on a fabricated exception: the code, where, and rax / rsi; returns its answer and the rip.
    fn raise(code: i32, at: usize, rax: u64, rsi: u64, most: Duration, read_u64: &impl Fn(usize) -> Option<u64>) -> (bool, u64) {
        // SAFETY: zeroed plain-data structs of the system's types.
        let (mut record, mut ctx): (EXCEPTION_RECORD, CONTEXT) = unsafe { (std::mem::zeroed(), std::mem::zeroed()) };
        record.ExceptionCode = code;
        record.ExceptionAddress = at as *mut _;
        ctx.Rax = rax;
        ctx.Rsi = rsi;
        ctx.Rip = 0x77;
        let answer = recover_for(&take(), &record, &mut ctx, most, read_u64);
        (answer, ctx.Rip)
    }

    #[test]
    fn the_take_goes_on_at_its_test_only_when_a_context_is_back() {
        let head = AtomicU64::new(1);
        let read = pool(&head);
        let (brk, at, short) = (EXCEPTION_BREAKPOINT, BASE + BREAKS, Duration::from_millis(30));
        assert_eq!(raise(brk, at, FREE_NONE, RSI, short, &read), (true, (BASE + RETEST) as u64));
        // Not the take's breakpoint, or not a breakpoint: untouched.
        assert_eq!(raise(brk, at + 0x10, FREE_NONE, RSI, short, &read), (false, 0x77));
        assert_eq!(raise(brk, at, FREE_NONE, 0, short, &read), (false, 0x77));
        assert_eq!(raise(0xc000_0005u32 as i32, at, FREE_NONE, RSI, short, &read), (false, 0x77));
        // Still empty after the wait: the break goes on.
        head.store(FREE_NONE, Ordering::Release);
        let before = counts().1;
        assert_eq!(raise(brk, at, FREE_NONE, RSI, short, &read), (false, 0x77));
        assert!(counts().1 > before);
    }

    #[test]
    fn the_take_waits_for_another_threads_context() {
        let head: &'static AtomicU64 = Box::leak(Box::new(AtomicU64::new(FREE_NONE)));
        let giver = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(20));
            head.store(1, Ordering::Release);
        });
        let read = pool(head);
        assert_eq!(raise(EXCEPTION_BREAKPOINT, BASE + BREAKS, FREE_NONE, RSI, Duration::from_secs(5), &read), (true, (BASE + RETEST) as u64));
        giver.join().unwrap();
    }

    #[test]
    fn on_unless_an_off_word() {
        assert!(!off(None));
        assert!(!off(Some("1".as_ref())));
        assert!(off(Some("0".as_ref())));
        assert!(off(Some(" OFF ".as_ref())));
    }
}
