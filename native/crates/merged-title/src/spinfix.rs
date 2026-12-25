//! Spin hygiene in three hot title routines, behind `LARP_SPIN_FIX` (off by
//! default: nothing is placed). Port of larp-more-better v0.6.0 (source
//! 58cf4da, GPL-3.0) `apps/larp/src/hooks.rs` (`spin_fixes`,
//! `critical_lock_hook`, `mpmc_pop_hook`, `frameheap_alloc_hook`; its
//! `LARP_TTAS_SPINFIX` / `W5-TTAS-SPINFIX`, on by default there) and
//! `crates/larp-game/src/hooks.rs` (`SpinFixes`), from REA.
//!
//! `LARP_SPIN_FIX=1` (or `on`, `all`) places all three; a comma list of
//! `lock`, `pop`, `heap` places only those.
//!
//! - `lock`: `sysCriticalSectionToken::Lock` (title+0x4b40, recursive; owner
//!   word `tid << 32 | 1`, free `0xffffffff00000000`, depth at +0x10, spin
//!   budget at +0x1c) tries `lock cmpxchg` up to the budget times, each
//!   followed by `pause`, then calls its slow waiter (+0xa7c330). Replaced by
//!   the same lock, test-and-test-and-set: the word is read until it looks
//!   free before a compare-exchange, the budget capped at 1024
//!   (`LARP_SPIN_FIX_CAP`, 0..=16384, lowers or raises the cap), then the
//!   title's own slow waiter as before. The thread id comes from the title's
//!   own cached one (its TLS block +0x1454) as the title reads it.
//! - `pop`: the 2048-slot MPMC job-queue pop (title+0x4d9da60) retries with
//!   no `pause`; replaced by the same pop with `pause` on a retry.
//! - `heap`: the frame heap's bump allocator (title+0x31e30) aligns with
//!   64-bit `div`; replaced (detour) by the same bump with shifts and masks
//!   for power-of-two alignments (and the title's 0x30 class), passing to the
//!   title's own code whenever its fast path does not apply.
//!
//! Each site is written only on build 1.0.2.1 (its hash) and only if its
//! entry bytes are as that build has them (`replace`/`detour` compare them);
//! a site that does not match is left out and said, the others stand.
//! Checked when ported against our copy of the title's executable 1.0.2.1: the
//! three entries match, the lock and pop bodies decode to the semantics
//! reproduced here, and the allocator's five tables are the ones its own
//! `lea`s name (0x62085c0, 0x77ae2a0, 0x77ae310, 0x77ae1d0, 0x77ae340).
//! Placed after every hook that compares the lock's bytes (the weather fix,
//! the rain sky, the range allocator's lock calls): those then call this lock.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicU32, AtomicU64, AtomicUsize, Ordering};

const RETAIL: &str = "b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93";

/// push r15, r14, rsi, rdi, rbp, rbx; sub rsp, 28h.
const LOCK: usize = 0x4B40;
const LOCK_ENTRY: [u8; 12] = [0x41, 0x57, 0x41, 0x56, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xEC, 0x28];
const LOCK_SLOW_WAIT: usize = 0xA7_C330;
const GET_CURRENT_TID: usize = 0x10D_65A0;
const TLS_TID_AT: usize = 0x1454;
/// mov eax, [rcx+4]; mov r8d, eax; mov edx, eax.
const POP: usize = 0x4D9_DA60;
const POP_ENTRY: [u8; 8] = [0x8B, 0x41, 0x04, 0x41, 0x89, 0xC0, 0x89, 0xC2];
/// push r15..rbx; sub rsp, 38h.
const HEAP_ALLOC: usize = 0x3_1E30;
const HEAP_ENTRY: [u8; 16] = [0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xEC, 0x38];
const HEAP_ALIGN_TABLE: usize = 0x620_85C0;
const HEAP_BIAS: usize = 0x77A_E2A0;
const HEAP_BASE: usize = 0x77A_E310;
const HEAP_BUFFERS: usize = 0x77A_E1D0;
const HEAP_BUFFER_STRIDE: usize = 0x18;
const HEAP_STATE: usize = 0x77A_E340;

const CS_FREE_OWNER: u64 = 0xFFFF_FFFF_0000_0000;
const CS_SPIN_CAP_DEFAULT: u32 = 1024;
const MPMC_RING_MASK: u32 = 0x7FF;
const MPMC_RING_STRIDE: u32 = 0x800;

struct State {
    base: usize,
    tls_index: Option<u32>,
    cap: u32,
}

static STATE: OnceLock<State> = OnceLock::new();
static HEAP_ALLOC_ORIG: AtomicUsize = AtomicUsize::new(0);

#[inline]
fn current_tls_array() -> usize {
    let array: usize;
    // SAFETY: reads ThreadLocalStoragePointer from the Win64 TEB (`gs:[0x58]`).
    unsafe { std::arch::asm!("mov {}, gs:[0x58]", out(reg) array, options(nostack, readonly, preserves_flags)) };
    array
}

/// The title's thread id as its lock reads it: its TLS block's cached id,
/// filled from `GetCurrentThreadId` (the title's import thunk) when unset.
#[inline]
fn title_tid(state: &State) -> u32 {
    // SAFETY: the title's `GetCurrentThreadId` import thunk.
    let get_tid: extern "system" fn() -> u32 = unsafe { std::mem::transmute(state.base + GET_CURRENT_TID) };
    let Some(index) = state.tls_index else { return get_tid() };
    let array = current_tls_array();
    if array == 0 {
        return get_tid();
    }
    // SAFETY: `index` is the OS's static TLS slot of the mapped title image.
    let block = unsafe { *((array as *const usize).add(index as usize)) };
    if block == 0 {
        return get_tid();
    }
    let slot = (block + TLS_TID_AT) as *mut u32;
    // SAFETY: the title's cached thread id in its own TLS block.
    unsafe {
        if *slot != u32::MAX {
            return *slot;
        }
        let tid = get_tid();
        *slot = tid;
        tid
    }
}

/// The title's recursive lock at `lock` taken by `tid`, test-and-test-and-set.
#[inline]
fn acquire(lock: usize, tid: u32, cap: u32, mut slow_wait: impl FnMut(usize, u32, u64) -> u64) {
    // SAFETY: `lock` is the title's 32-byte `sysCriticalSectionToken`.
    let owner = unsafe { &*(lock as *const AtomicU64) };
    let depth = (lock + 0x10) as *mut u32;
    // SAFETY: as above.
    let budget = unsafe { *((lock + 0x1C) as *const u32) };
    let mut observed = owner.load(Ordering::Relaxed);
    if (observed >> 32) as u32 == tid {
        // SAFETY: this thread holds it already.
        unsafe { *depth = (*depth).wrapping_add(1) };
        return;
    }
    let desired = ((tid as u64) << 32) | 1;
    let mut rem = budget.min(cap);
    let mut backoff = 1u32;
    while rem > 0 {
        if observed == CS_FREE_OWNER {
            match owner.compare_exchange_weak(CS_FREE_OWNER, desired, Ordering::Acquire, Ordering::Relaxed) {
                Ok(_) => {
                    // SAFETY: just taken by this thread.
                    unsafe { *depth = 1 };
                    return;
                }
                Err(now) => observed = now,
            }
        } else {
            for _ in 0..backoff {
                std::hint::spin_loop();
            }
            if backoff < 4 {
                backoff <<= 1;
            }
            observed = owner.load(Ordering::Relaxed);
        }
        rem -= 1;
    }
    loop {
        while observed != CS_FREE_OWNER {
            if (slow_wait(lock, tid, observed) as u8) != 0 {
                return;
            }
            observed = owner.load(Ordering::Relaxed);
        }
        match owner.compare_exchange(CS_FREE_OWNER, desired, Ordering::Acquire, Ordering::Relaxed) {
            Ok(_) => {
                // SAFETY: just taken by this thread.
                unsafe { *depth = 1 };
                return;
            }
            Err(now) => observed = now,
        }
    }
}

extern "system" fn lock_hook(lock: usize) {
    let Some(state) = STATE.get() else { return };
    let tid = title_tid(state);
    // SAFETY: the title's slow waiter `(lock, tid, observed) -> al`.
    let slow_wait: extern "system" fn(usize, u32, u64) -> u64 = unsafe { std::mem::transmute(state.base + LOCK_SLOW_WAIT) };
    acquire(lock, tid, state.cap, |l, t, o| slow_wait(l, t, o));
}

/// The title's 2048-slot MPMC pop (`[q+4]` the pop cursor, sequences at
/// `q+8`, items at `q+0x2008`), with `pause` on a retry. 0 when empty.
extern "system" fn pop_hook(queue: usize) -> u64 {
    // SAFETY: the title's queue (layout of title+0x4d9da60).
    let dequeue = unsafe { &*((queue + 0x04) as *const AtomicU32) };
    let seqs = (queue + 0x08) as *const AtomicU32;
    let items = (queue + 0x2008) as *const u64;
    let mut pos = dequeue.load(Ordering::Relaxed);
    loop {
        let idx = (pos & MPMC_RING_MASK) as usize;
        // SAFETY: `idx < 2048`.
        let seq_cell = unsafe { &*seqs.add(idx) };
        let expected = pos.wrapping_add(1);
        let diff = seq_cell.load(Ordering::Acquire).wrapping_sub(expected) as i32;
        if diff == 0 {
            match dequeue.compare_exchange_weak(pos, expected, Ordering::AcqRel, Ordering::Relaxed) {
                Ok(_) => {
                    // SAFETY: slot `idx` is this consumer's until its sequence is stored.
                    let item = unsafe { *items.add(idx) };
                    seq_cell.store(pos.wrapping_add(MPMC_RING_STRIDE), Ordering::Release);
                    return item;
                }
                Err(now) => {
                    std::hint::spin_loop();
                    pos = now;
                }
            }
        } else if diff < 0 {
            return 0;
        } else {
            std::hint::spin_loop();
            pos = dequeue.load(Ordering::Relaxed);
        }
    }
}

#[inline]
fn binary_gcd(mut u: u64, mut v: u64) -> u64 {
    if u == 0 {
        return v;
    }
    if v == 0 {
        return u;
    }
    let shift = (u | v).trailing_zeros();
    u >>= u.trailing_zeros();
    loop {
        v >>= v.trailing_zeros();
        if u > v {
            std::mem::swap(&mut u, &mut v);
        }
        v -= u;
        if v == 0 {
            return u << shift;
        }
    }
}

#[inline]
fn heap_lcm(table_align: u64, caller_align: u64) -> Option<u64> {
    if table_align == 0 || caller_align == 0 {
        return None;
    }
    if table_align.is_power_of_two() && caller_align.is_power_of_two() && table_align.trailing_zeros() + caller_align.trailing_zeros() < 64 {
        return Some(table_align.max(caller_align));
    }
    if table_align == 0x30 && caller_align.is_power_of_two() && caller_align <= (1u64 << 57) {
        return Some(if caller_align <= 16 { 0x30 } else { caller_align * 3 });
    }
    let g = binary_gcd(table_align, caller_align);
    let lcm = table_align.wrapping_mul(caller_align) / g;
    (lcm != 0).then_some(lcm)
}

#[inline]
fn rem_fast(x: u64, align: u64) -> u64 {
    if align.is_power_of_two() { x & (align - 1) } else { x % align }
}

#[inline]
fn align_up(off: u64, delta: u64, align: u64) -> u64 {
    let sum = delta.wrapping_add(off);
    if rem_fast(sum, align) == 0 {
        off
    } else {
        let a = align.wrapping_add(sum).wrapping_sub(1);
        let b = align.wrapping_add(off).wrapping_sub(1);
        b.wrapping_sub(rem_fast(a, align))
    }
}

#[inline]
fn align_down(off: u64, delta: u64, align: u64) -> u64 {
    off.wrapping_sub(rem_fast(delta.wrapping_add(off), align))
}

/// The bump on `state` (`low: bottom end, high: top end`, both 32-bit), from
/// the bottom or (reverse) from the top; `None` when it does not fit.
#[inline]
fn bump(state_slot: &AtomicU64, size32: u32, reverse: bool, delta: u64, lcm: u64) -> Option<u32> {
    let mut state = state_slot.load(Ordering::Relaxed);
    loop {
        let (aligned, next) = if !reverse {
            let low = state as u32 as u64;
            let high = (state >> 32) as u32;
            let aligned = align_up(low, delta, lcm) as u32;
            let end = aligned.wrapping_add(size32);
            if (end as i32) > (high as i32) {
                return None;
            }
            (aligned, (end as i32 as i64 as u64) | (state & 0xFFFF_FFFF_0000_0000))
        } else {
            let top = ((state >> 32) as u32).wrapping_sub(size32) & 0xFFFF_FF80;
            let aligned = align_down(top as u64, delta, lcm) as u32;
            if (state as i32) > (aligned as i32) {
                return None;
            }
            (aligned, (state as i32 as i64 as u64) | ((aligned as u64) << 32))
        };
        match state_slot.compare_exchange_weak(state, next, Ordering::AcqRel, Ordering::Relaxed) {
            Ok(_) => return Some(aligned),
            Err(now) => {
                std::hint::spin_loop();
                state = now;
            }
        }
    }
}

extern "system" fn heap_alloc_hook(size: u64, reverse: u64, class: u64, caller_align: u64, heap: u64) -> u64 {
    // SAFETY: the detour's trampoline to the title's own allocator.
    let original: extern "system" fn(u64, u64, u64, u64, u64) -> u64 =
        unsafe { std::mem::transmute(HEAP_ALLOC_ORIG.load(Ordering::Acquire)) };
    let Some(state) = STATE.get() else {
        return original(size, reverse, class, caller_align, heap);
    };
    let b = state.base;
    let class = (class as u32) as usize;
    // SAFETY: the title's table of u64 alignments by class.
    let table_align = unsafe { *((b + HEAP_ALIGN_TABLE + class * 8) as *const u64) };
    let Some(lcm) = heap_lcm(table_align, caller_align) else {
        return original(size, reverse, class as u64, caller_align, heap);
    };
    let heap_i = (heap as u32) as usize;
    // SAFETY: the title's frame-heap arrays, indexed by heap (u32).
    let (delta, base_slot, state_slot) = unsafe {
        let bias = *((b + HEAP_BIAS + heap_i * 4) as *const u32) as u64;
        let base_slot = &*((b + HEAP_BASE + heap_i * 8) as *const AtomicU64);
        let buf_base = *((b + HEAP_BUFFERS + heap_i * HEAP_BUFFER_STRIDE) as *const u64);
        let slot = &*((b + HEAP_STATE + heap_i * 8) as *const AtomicU64);
        (bias.wrapping_add(base_slot.load(Ordering::Relaxed)).wrapping_sub(buf_base), base_slot, slot)
    };
    take(base_slot, state_slot, size as u32, (reverse as u8) != 0, delta, lcm)
        .unwrap_or_else(|| original(size, reverse, class as u64, caller_align, heap))
}

/// [`bump`]'s bytes as an address. The heap's base is read after the
/// exchange, as the title does: the state then says which frame's buffer the
/// bytes are in. Read before it, a flip in between gave the last frame's
/// buffer with an offset into the new one, over bytes the card may still
/// read and where nothing of the new frame is looked for.
#[inline]
fn take(base_slot: &AtomicU64, state_slot: &AtomicU64, size32: u32, reverse: bool, delta: u64, lcm: u64) -> Option<u64> {
    let offset = bump(state_slot, size32, reverse, delta, lcm)?;
    Some((offset as u64).wrapping_add(base_slot.load(Ordering::Relaxed)))
}

/// Which of the three `LARP_SPIN_FIX` asks for: (lock, pop, heap).
fn asked(value: Option<&str>) -> (bool, bool, bool) {
    let Some(v) = value.map(str::trim).filter(|v| !v.is_empty()) else { return (false, false, false) };
    let v = v.to_ascii_lowercase();
    if matches!(v.as_str(), "0" | "off" | "false" | "no") {
        return (false, false, false);
    }
    if matches!(v.as_str(), "1" | "on" | "true" | "yes" | "all") {
        return (true, true, true);
    }
    let parts: Vec<&str> = v.split(',').map(str::trim).collect();
    (parts.contains(&"lock"), parts.contains(&"pop"), parts.contains(&"heap"))
}

/// Places the asked-for fixes.
///
/// # Safety
/// `base` is the mapped title image; no title code runs yet.
pub unsafe fn install(hash: &str, base: usize) {
    let value = std::env::var("LARP_SPIN_FIX").ok();
    let (lock, pop, heap) = asked(value.as_deref());
    if !(lock || pop || heap) {
        if value.as_deref().is_some_and(|v| !v.trim().is_empty() && !matches!(v.trim(), "0" | "off")) {
            tracing::warn!("LARP_SPIN_FIX={}: not known (1, or lock,pop,heap); nothing placed", value.unwrap_or_default());
        }
        return;
    }
    if hash != RETAIL {
        tracing::warn!("spin fix (LARP_SPIN_FIX): only for build 1.0.2.1; nothing placed");
        return;
    }
    let cap = std::env::var("LARP_SPIN_FIX_CAP")
        .ok()
        .and_then(|s| s.trim().parse::<u32>().ok())
        .filter(|&v| v <= 16_384)
        .unwrap_or(CS_SPIN_CAP_DEFAULT);
    if STATE.set(State { base, tls_index: crate::loader::title_tls_index(), cap }).is_err() {
        return;
    }
    let say = |r: Result<(), crate::loader::DetourError>| match r {
        Ok(()) => "on".to_string(),
        Err(e) => format!("not placed ({e})"),
    };
    // SAFETY: each call compares the entry it replaces; the hooks have the functions'
    // signatures and do all their callers rely on (see the module's notes).
    let (l, p, h) = unsafe {
        (
            lock.then(|| say(crate::loader::replace(base + LOCK, &LOCK_ENTRY, lock_hook as *const () as usize))),
            pop.then(|| say(crate::loader::replace(base + POP, &POP_ENTRY, pop_hook as *const () as usize))),
            heap.then(|| {
                say(crate::loader::detour(base + HEAP_ALLOC, &HEAP_ENTRY, &[], heap_alloc_hook as *const () as usize, &HEAP_ALLOC_ORIG))
            }),
        )
    };
    let off = || "off".to_string();
    tracing::info!(
        "spin fix (LARP_SPIN_FIX): lock title+{LOCK:#x} test-and-test-and-set (cap {cap}): {}; job pop title+{POP:#x} pause: {}; frame heap title+{HEAP_ALLOC:#x} without div: {}",
        l.unwrap_or_else(off),
        p.unwrap_or_else(off),
        h.unwrap_or_else(off),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asked_reads_all_or_a_list() {
        assert_eq!(asked(None), (false, false, false));
        assert_eq!(asked(Some("0")), (false, false, false));
        assert_eq!(asked(Some("1")), (true, true, true));
        assert_eq!(asked(Some("lock, heap")), (true, false, true));
        assert_eq!(asked(Some("pop")), (false, true, false));
    }

    #[test]
    fn the_lock_is_recursive_and_takes_a_free_word() {
        let mut lock = [0u64; 4];
        lock[0] = CS_FREE_OWNER;
        // SAFETY: the 32-byte fake token: budget 8.
        unsafe { ((lock.as_mut_ptr() as usize + 0x1C) as *mut u32).write(8) };
        let at = lock.as_mut_ptr() as usize;
        acquire(at, 7, 1024, |_, _, _| panic!("free: no slow wait"));
        assert_eq!(lock[0], (7u64 << 32) | 1);
        acquire(at, 7, 1024, |_, _, _| panic!("own: no slow wait"));
        // SAFETY: depth at +0x10.
        assert_eq!(unsafe { ((at + 0x10) as *const u32).read() }, 2);
        // Another thread: the budget runs out, then the slow waiter decides.
        let mut waited = 0;
        acquire(at, 9, 1024, |_, _, _| {
            waited += 1;
            1
        });
        assert_eq!(waited, 1);
    }

    #[test]
    fn the_pop_takes_in_order_and_returns_zero_when_empty() {
        // 4 + 4 + 2048*4 + 2048*8 bytes.
        let mut q = vec![0u64; (0x2008 + 2048 * 8) / 8 + 1];
        let at = q.as_mut_ptr() as usize;
        let seq = |i: usize| (at + 8 + 4 * i) as *mut u32;
        let item = |i: usize| (at + 0x2008 + 8 * i) as *mut u64;
        // SAFETY: inside `q`. Slot 0 published (seq = pos + 1), slot 1 not (seq = 1).
        unsafe {
            seq(0).write(1);
            item(0).write(0xabc);
            seq(1).write(1);
        }
        assert_eq!(pop_hook(at), 0xabc);
        assert_eq!(unsafe { seq(0).read() }, 0x800);
        assert_eq!(pop_hook(at), 0);
    }

    #[test]
    fn the_heap_aligns_as_the_division_would() {
        for (t, c) in [(16u64, 16u64), (16, 256), (0x30, 16), (0x30, 64), (0x60, 8), (24, 40)] {
            let lcm = heap_lcm(t, c).unwrap();
            let g = { let (mut a, mut b) = (t, c); while b != 0 { (a, b) = (b, a % b); } a };
            assert_eq!(lcm, t / g * c, "{t} {c}");
            for off in [0u64, 1, 17, 0x31, 1000] {
                for delta in [0u64, 8, 0x30, 12345] {
                    let up = align_up(off, delta, lcm);
                    assert_eq!((up + delta) % lcm, 0);
                    assert!(up >= off && up < off + lcm);
                    let down = align_down(off + lcm, delta, lcm);
                    assert_eq!((down + delta) % lcm, 0);
                }
            }
        }
    }

    #[test]
    fn the_heap_address_is_on_the_base_that_stands_after_the_exchange() {
        let (base, slot) = (AtomicU64::new(0x7_0000_0000), AtomicU64::new((4096u64 << 32) | 0x10));
        assert_eq!(take(&base, &slot, 0x40, false, 0, 0x100), Some(0x7_0000_0100));
        assert_eq!(take(&base, &slot, 8192, false, 0, 0x100), None, "full");
        // A flip between the read of the slots and the exchange: the new base is used.
        base.store(0x9_0000_0000, Ordering::Relaxed);
        assert_eq!(take(&base, &slot, 0x40, false, 0, 0x100), Some(0x9_0000_0200));
    }
}
