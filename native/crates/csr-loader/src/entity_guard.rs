//! csr: the title's entity test reading the model of an entity whose model it does not know (build 1.0.2.1) counts that entity as no
//! match instead of ending the game. On by default; `LARP_ENTITY_GUARD=0` leaves the crash.
//!
//! A search of the entities near a place (the closest-vehicle native and three others) tests each entity by looking up its model. For an
//! entity whose model the lookup does not know (a vehicle a script or a mod made from a model the title has no entry for, or one being
//! taken away) the lookup gives 0 and the test reads address 8 at `+0x4aad563`. Such an entity now leaves by the test's own "no match"
//! exit (`+0x4aad5e9`), as any entity its filters turn down does, and the search goes on to the next one, for every caller.
//!
//! All or none: every byte of the test that this relies on (its entry, the lookup and its result's copies, the read, the loop's step,
//! the exit, and a caller) is compared when the title is mapped, before any of it runs ([`pass_unknown_models`]). At a fault only a read
//! of address 8 with r14 0 at that one instruction qualifies (its bytes and the exit's compared again); any other fault ends the run as
//! before. Said in the log at the 1st, 2nd, 4th, 8th... time, and the count once more as the game ends.
//!
//! Lineage: Clancy v1.11.0 (`clancy-loader/src/entity_test.rs` and the layout in `hooks.rs`, its `CLANCY_ENTITY_FAULT`), as carried by
//! SHADDER v12.0 (`larp-loader/src/entity_test.rs`, by shadder6), both GPL-3.0-or-later; the layout is theirs, with their tests.

use crate::crash::diagnostic_read;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering::Relaxed};
use windows_sys::Win32::Foundation::EXCEPTION_ACCESS_VIOLATION;
use windows_sys::Win32::System::Diagnostics::Debug::{CONTEXT, EXCEPTION_RECORD};

/// `mov rcx, [r14+8]; call ...`: the read of the looked-up model.
const MODEL_READ: usize = 0x4aad563;
/// The field read, of a null model.
const MODEL_FIELD: usize = 0x8;
/// The test's "no match": `xor ebp, ebp; mov eax, ebp; add rsp, 0x78; pop ...; ret`.
const NO_MATCH: usize = 0x4aad5e9;
/// The two places compared again at each fault.
const AT_FAULT: [(usize, &[u8]); 2] = [
    (MODEL_READ, &[0x49, 0x8b, 0x4e, 0x08, 0xe8, 0x14, 0x8d, 0x30, 0x00]),
    (NO_MATCH, &[0x31, 0xed, 0x89, 0xe8, 0x48, 0x83, 0xc4, 0x78, 0x5b, 0x5d, 0x5f, 0x5e, 0x41, 0x5c, 0x41, 0x5d, 0x41, 0x5e, 0x41, 0x5f, 0xc3]),
];
/// The rest of the test's code this relies on: its entry (seven pushes, `sub rsp, 0x78`: the exit's frame), the lookup and its result
/// copied to r15 and r14, the loop's step, and a caller (`+0x4ab3863`).
const CODE: [(usize, &[u8]); 4] = [
    (0x4aad3a0, &[0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xec, 0x78]),
    (0x4aad519, &[0xe8, 0x62, 0x62, 0x40, 0x00, 0x49, 0x89, 0xc7, 0x49, 0x89, 0xc6]),
    (0x4aad5c6, &[0xff, 0xc3, 0xeb, 0x99]),
    (0x4ab3863, &[0xe8, 0x38, 0x9b, 0xff, 0xff, 0x84, 0xc0, 0x74, 0x15]),
];

/// Whether every `(rva, bytes)` of `code` is at `base` as named, `read` filling a buffer from an address or saying it cannot.
fn code_is(base: usize, code: &[(usize, &[u8])], read: &impl Fn(usize, &mut [u8]) -> bool) -> bool {
    // No allocation: this runs in the exception handler too.
    let mut found = [0u8; 32];
    code.iter().all(|&(rva, want)| {
        found.get_mut(..want.len()).is_some_and(|found| base.checked_add(rva).is_some_and(|at| read(at, found)) && found == want)
    })
}

/// Where the entity test goes on when a fault at `rip` (the title at `base`; `r14` the faulting thread's; `kind` 0 read; at `address`)
/// is its read of an unknown model: its own "no match". `None` for anything else.
fn no_match(base: usize, rip: usize, r14: u64, kind: usize, address: usize, read: &impl Fn(usize, &mut [u8]) -> bool) -> Option<usize> {
    if kind != 0 || r14 != 0 || address != MODEL_FIELD || rip != base.checked_add(MODEL_READ)? || !code_is(base, &AT_FAULT, read) {
        return None;
    }
    base.checked_add(NO_MATCH)
}

fn live(at: usize, buf: &mut [u8]) -> bool {
    at >= 0x1_0000 && diagnostic_read(at, buf)
}

/// Whether `LARP_ENTITY_GUARD` (its value) leaves the crash: an off word.
fn off(value: Option<&std::ffi::OsStr>) -> bool {
    value.is_some_and(|v| matches!(v.to_string_lossy().trim().to_ascii_lowercase().as_str(), "0" | "off" | "false" | "no"))
}

/// Where the title is mapped, its code as [`CODE`] and [`AT_FAULT`] say; nought: such a read is left to crash.
static TITLE: AtomicUsize = AtomicUsize::new(0);
static PASSED: AtomicU64 = AtomicU64::new(0);

/// Has such entities count as no match in the title mapped at `base` (before any of it runs), if its code is the build's at every byte
/// this relies on; whether it does.
pub(crate) fn pass_unknown_models(base: usize) -> bool {
    let on = !off(std::env::var_os("LARP_ENTITY_GUARD").as_deref()) && fits(base, &live);
    TITLE.store(if on { base } else { 0 }, Relaxed);
    on
}

fn fits(base: usize, read: &impl Fn(usize, &mut [u8]) -> bool) -> bool {
    base != 0 && code_is(base, &CODE, read) && code_is(base, &AT_FAULT, read)
}

/// For the crash handler: the entity test's read of a model the title does not know leaves by the test's "no match" (`true`: go on
/// there).
pub(crate) fn recover(record: &EXCEPTION_RECORD, ctx: &mut CONTEXT) -> bool {
    let base = TITLE.load(Relaxed);
    if base == 0 || record.ExceptionCode != EXCEPTION_ACCESS_VIOLATION || record.NumberParameters < 2 {
        return false;
    }
    let (kind, address) = (record.ExceptionInformation[0], record.ExceptionInformation[1]);
    let Some(resume) = no_match(base, ctx.Rip as usize, ctx.R14, kind, address, &live) else {
        return false;
    };
    ctx.Rip = resume as u64;
    let n = PASSED.fetch_add(1, Relaxed) + 1;
    if n.is_power_of_two() {
        tracing::warn!(
            "entity: the title's entity test read the model of an entity whose model it does not know (title+{MODEL_READ:#x}): that \
             entity counts as no match and the game goes on ({n} so far; said at the 1st, 2nd, 4th... time; LARP_ENTITY_GUARD=0 leaves the \
             crash)"
        );
    }
    true
}

/// The entities passed so far.
pub(crate) fn count() -> u64 {
    PASSED.load(Relaxed)
}

#[cfg(test)]
mod tests {
    use super::*;

    // A player's report: read 0x8 at +0x4aad563, r14 0, called from +0x4ab3868.
    const BASE: usize = 0x7ffe_3bc1_c000;

    /// The title's code as the tables name it, with `patch` over it.
    fn code(patch: Option<(usize, &[u8])>) -> impl Fn(usize, &mut [u8]) -> bool + use<> {
        let mut regions: Vec<(usize, Vec<u8>)> = CODE.iter().chain(&AT_FAULT).map(|&(rva, b)| (BASE + rva, b.to_vec())).collect();
        if let Some((at, bytes)) = patch {
            for (start, b) in &mut regions {
                if at >= *start && at + bytes.len() <= *start + b.len() {
                    b[at - *start..at - *start + bytes.len()].copy_from_slice(bytes);
                }
            }
        }
        move |at: usize, buf: &mut [u8]| {
            regions
                .iter()
                .find(|(start, b)| at >= *start && at + buf.len() <= start + b.len())
                .map(|(start, b)| buf.copy_from_slice(&b[at - start..at - start + buf.len()]))
                .is_some()
        }
    }

    #[test]
    fn an_unknown_model_leaves_by_the_tests_own_no_match() {
        assert!(fits(BASE, &code(None)));
        assert_eq!(no_match(BASE, BASE + MODEL_READ, 0, 0, 8, &code(None)), Some(BASE + NO_MATCH));
    }

    #[test]
    fn any_other_fault_is_left_to_end_the_run() {
        let at = BASE + MODEL_READ;
        // A model that is there (r14 not 0), a write, another address, another place.
        assert!(no_match(BASE, at, 0x1000, 0, 8, &code(None)).is_none());
        assert!(no_match(BASE, at, 0, 1, 8, &code(None)).is_none());
        assert!(no_match(BASE, at, 0, 0, 0x10, &code(None)).is_none());
        assert!(no_match(BASE, at, 0, 8, 8, &code(None)).is_none());
        assert!(no_match(BASE, at + 4, 0, 0, 8, &code(None)).is_none());
        assert!(no_match(BASE, BASE + NO_MATCH, 0, 0, 8, &code(None)).is_none());
        // Other code: another build, or a patch over any checked byte (all or none at start; the two places again at a fault).
        for &(rva, bytes) in CODE.iter().chain(&AT_FAULT) {
            for i in 0..bytes.len() {
                let read = code(Some((BASE + rva + i, &[bytes[i] ^ 0xff])));
                assert!(!fits(BASE, &read), "{rva:#x}+{i}");
                if AT_FAULT.iter().any(|&(r, _)| r == rva) {
                    assert!(no_match(BASE, at, 0, 0, 8, &read).is_none(), "{rva:#x}+{i}");
                }
            }
        }
        // Code that cannot be read.
        assert!(no_match(BASE, at, 0, 0, 8, &|_: usize, _: &mut [u8]| false).is_none());
    }

    #[test]
    fn the_layout_fits_the_checks() {
        assert!(CODE.iter().chain(&AT_FAULT).all(|(_, b)| !b.is_empty() && b.len() <= 32));
        // The read of the model's entry, and the "no match" exit.
        assert_eq!(AT_FAULT[0].1[..4], [0x49, 0x8b, 0x4e, 0x08]);
        assert_eq!(AT_FAULT[1].1[..4], [0x31, 0xed, 0x89, 0xe8]);
    }

    #[test]
    fn on_unless_an_off_word() {
        assert!(!off(None));
        assert!(!off(Some("1".as_ref())));
        assert!(off(Some("0".as_ref())));
    }
}
