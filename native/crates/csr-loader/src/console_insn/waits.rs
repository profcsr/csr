//! `monitorx` and `mwaitx` replaced in the title's code the first time they
//! fault, so that they never fault again (csr; from larp, which took it from
//! ReVictory's `victory-loader/src/console_insn.rs`, GPL-3.0-or-later).
//!
//! Emulated, each pass of the title's `monitorx`/`mwaitx` waits is a trip
//! into Windows and back through every vectored handler; on a processor
//! without them (every Intel one) ReVictory counted 25,000 such exceptions a
//! second together with `clzero`. The `clzero` loops are patched at load time
//! here already ([`super::patch_clzero_loops`]); the waits were not. The
//! replacement does what [`super::apply`] does for them: `monitorx` nothing,
//! `mwaitx` a `pause`. An AMD processor has both and never faults on them, so
//! nothing changes there.
//!
//! `LARP_PATCH_WAITS=0`: emulated at every fault, as before.
//!
//! [`PATCHING`] is also the lock of the `insertq` thunks
//! ([`super::insertq_thunk`]): two threads changing one page's protection
//! would leave it as one of them found it.

use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

use windows_sys::Win32::System::Diagnostics::Debug::FlushInstructionCache;
use windows_sys::Win32::System::Memory::{PAGE_EXECUTE_READWRITE, VirtualProtect};
use windows_sys::Win32::System::Threading::GetCurrentProcess;

/// `monitorx` (`0F 01 FA`) becomes a 3-byte no-op.
const MONITORX_PATCH: [u8; 3] = [0x0f, 0x1f, 0x00];
/// `mwaitx` (`0F 01 FB`) becomes `pause` and a no-op.
const MWAITX_PATCH: [u8; 3] = [0xf3, 0x90, 0x90];

/// One thread at a time changes code.
pub(super) static PATCHING: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Places replaced so far (diagnostics).
static PATCHED: AtomicU64 = AtomicU64::new(0);

/// Whether `monitorx`/`mwaitx` are replaced (`LARP_PATCH_WAITS=0`: emulated each time).
fn on() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| {
        let on = std::env::var_os("LARP_PATCH_WAITS").is_none() || csr_core::switch::on("LARP_PATCH_WAITS");
        tracing::info!(
            "console instructions: LARP_PATCH_WAITS={} ({})",
            u8::from(on),
            if on { "monitorx/mwaitx replaced in the title's code the first time they fault" } else { "emulated at every fault" }
        );
        on
    })
}

/// Called after a `monitorx` (`mwait` false) or `mwaitx` at `at` was
/// emulated, `bytes` its first bytes as read there: replaces it when it is
/// the 3-byte form.
///
/// # Safety
/// `at` is the address of the instruction the processor just faulted on, in
/// code that stays mapped.
pub(super) unsafe fn replace(at: u64, mwait: bool, len: u64, bytes: &[u8]) {
    if len != 3 || bytes.len() < 3 || !on() {
        return;
    }
    let was = [bytes[0], bytes[1], bytes[2]];
    let new = if mwait { MWAITX_PATCH } else { MONITORX_PATCH };
    // SAFETY: forwarded from the caller; the replacement does what the emulation does.
    if unsafe { patch(at as usize, was, new) } {
        let n = PATCHED.fetch_add(1, Relaxed) + 1;
        if n.is_power_of_two() {
            tracing::info!(places = n, last = if mwait { "mwaitx" } else { "monitorx" }, "console instructions: replaced in the title's code");
        }
    }
}

/// The emulator's hook (csr): `op`, at `at` and ending at `next`, `bytes` as
/// read there, just faulted: a wait is replaced ([`replace`]), an immediate
/// `insertq` becomes a call to its thunk ([`super::insertq_thunk`],
/// `LARP_PATCH_INSERTQ=0`: emulated). This execution is still emulated.
///
/// # Safety
/// `at` is the address of the instruction the processor just faulted on.
pub(super) unsafe fn replace_faulting(op: super::Op, at: u64, next: u64, bytes: &[u8]) {
    use super::{Field, Op};
    let len = next.saturating_sub(at);
    match op {
        // SAFETY (both): forwarded from the caller.
        Op::Monitorx => unsafe { replace(at, false, len, bytes) },
        Op::Mwaitx => unsafe { replace(at, true, len, bytes) },
        Op::Insertq { dst, src, field: Field::Immediate { len, index } } => unsafe {
            super::insertq_thunk::patch(at, next, dst, src, len, index)
        },
        _ => {}
    }
}

/// Whether `code` (at a place that raised an illegal-instruction exception
/// and decodes as none of ours) begins with a wait's stand-in written here:
/// another thread replaced it after this one faulted and before it read the
/// bytes, so this one goes back to run it.
pub(super) fn replaced_by_us(code: &[u8]) -> bool {
    matches!(code, [0x0f, 0x1f, 0x00, ..] | [0xf3, 0x90, 0x90, ..])
}

/// The aligned 16 bytes `word` around address `at` with the bytes at `at`
/// replaced; `None` where they do not all lie in those 16.
fn with_patch(word: u128, at: usize, patch: &[u8]) -> Option<u128> {
    let offset = at & 15;
    if offset + patch.len() > 16 {
        return None;
    }
    let mut bytes = word.to_le_bytes();
    bytes[offset..offset + patch.len()].copy_from_slice(patch);
    Some(u128::from_le_bytes(bytes))
}

/// Replaces the bytes at `at`, which are `was`, by `patch`, in one store that
/// other threads see whole: whether they are replaced now (not where they
/// cross 16 aligned bytes, or the page cannot be written).
///
/// # Safety
/// `at` is in code that stays mapped, and `patch` does for it what `was` does.
unsafe fn patch<const N: usize>(at: usize, was: [u8; N], patch: [u8; N]) -> bool {
    use std::sync::atomic::Ordering::SeqCst;
    if (at & 15) + N > 16 || !std::is_x86_feature_detected!("cmpxchg16b") {
        return false;
    }
    let _one = PATCHING.lock().unwrap_or_else(|e| e.into_inner());
    let word = (at & !15) as *mut u128;
    let here = (at & 15)..(at & 15) + N;
    let mut old = 0u32;
    // SAFETY: the aligned 16 bytes around the instruction lie in one page of
    // mapped code, made writable for the store and put back; the processor
    // has the instruction (asked above).
    unsafe {
        if VirtualProtect(word.cast(), 16, PAGE_EXECUTE_READWRITE, &mut old) == 0 {
            return false;
        }
        let mut now = std::arch::x86_64::cmpxchg16b(word, 0, 0, SeqCst, SeqCst);
        let done = loop {
            let bytes = &now.to_le_bytes()[here.clone()];
            if bytes == patch {
                // Another thread's fault at the same place: done already.
                break true;
            }
            let Some(new) = (bytes == was).then(|| with_patch(now, at, &patch)).flatten() else {
                break false;
            };
            let there = std::arch::x86_64::cmpxchg16b(word, now, new, SeqCst, SeqCst);
            if there == now {
                break true;
            }
            now = there;
        };
        VirtualProtect(word.cast(), 16, old, &mut old);
        FlushInstructionCache(GetCurrentProcess(), word.cast(), 16);
        done
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_patch_lands_inside_its_aligned_word_only() {
        let word = u128::from_le_bytes([0xAA; 16]);
        let got = with_patch(word, 0x1003, &MONITORX_PATCH).unwrap().to_le_bytes();
        assert_eq!(&got[3..6], &MONITORX_PATCH);
        assert!(got[..3].iter().chain(&got[6..]).all(|&b| b == 0xAA));
        assert!(with_patch(word, 0x100E, &MWAITX_PATCH).is_none());
    }

    #[test]
    fn stand_ins_are_known_and_others_are_not() {
        assert!(replaced_by_us(&[0x0f, 0x1f, 0x00, 0xcc]));
        assert!(replaced_by_us(&[0xf3, 0x90, 0x90]));
        assert!(!replaced_by_us(&[0x0f, 0x01, 0xfa]));
        assert!(!replaced_by_us(&[0x0f, 0x0b]));
    }

    /// A `monitorx` in a page of ours becomes the no-op, in place, and the
    /// bytes around it stay.
    #[test]
    fn a_wait_in_code_is_replaced_in_place() {
        use windows_sys::Win32::System::Memory::{MEM_COMMIT, MEM_RELEASE, MEM_RESERVE, VirtualAlloc, VirtualFree};
        // SAFETY: one fresh RWX page, freed below.
        let page = unsafe { VirtualAlloc(std::ptr::null(), 4096, MEM_COMMIT | MEM_RESERVE, PAGE_EXECUTE_READWRITE) } as *mut u8;
        assert!(!page.is_null());
        // SAFETY: inside the page.
        unsafe {
            std::ptr::write_bytes(page, 0xCC, 32);
            std::ptr::copy_nonoverlapping([0x0f, 0x01, 0xfa].as_ptr(), page.add(4), 3);
            assert!(patch(page as usize + 4, [0x0f, 0x01, 0xfa], MONITORX_PATCH));
            let bytes = std::slice::from_raw_parts(page, 16);
            assert_eq!(&bytes[4..7], &MONITORX_PATCH);
            assert!(bytes[..4].iter().chain(&bytes[7..]).all(|&b| b == 0xCC));
            // A second thread's fault at the same place finds it done.
            assert!(patch(page as usize + 4, [0x0f, 0x01, 0xfa], MONITORX_PATCH));
            VirtualFree(page.cast(), 0, MEM_RELEASE);
        }
    }
}
