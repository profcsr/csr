//! A pack entry whose type none of the title's three tables holds is passed over with the title's own "no type" (0xFF) instead of the
//! read of address 0xE that ends the game (build 1.0.2.1; `LARP_ENTRY_TYPE_GUARD`, on; `0` leaves the crash).
//!
//! The type getter (title+0x56ED70) asks three tables in turn for the record of a pack's entry. It tests the first two answers for null,
//! but reads the third's (the call at +0x56EDA6) unchecked: `mov al, [rax+0Eh]` at +0x56EDAB. A pack whose third table is missing or
//! damaged stops the title there, at the same pack in every run.
//!
//! The call is pointed at a function of ours that calls the title's lookup and, where it found nothing, answers a record of ours whose
//! type byte is 0xFF (and whose "has a size" byte at +0Fh is 0). Every reader of the type takes 0xFF as "none" (read in the build's code by
//! Clancy's author, the notes kept here):
//!
//! - +0x258E220 (registers an entry) and +0x258FB20 (lists a pack's entries) hand it to the module lookup at +0x55AEC90, whose first test
//!   is `cmp ecx, 0FFh` and whose answer is then null: the first stores the handle 0x0FFFFFFF and leaves, the second takes the next entry;
//! - +0x56EC70 and +0x56F130 compare it with the type asked for: no match;
//! - +0x28CD5B0 (search by text) has a case of its own for 0xFF; +0x3E5BA20 compares it with 0x46 and 0x66.
//!
//! The size reader (+0x28CDE50) calls the same lookup (+0x28CDEB8) and reads the record's +0Fh unchecked (+0x28CDEBD): it gets the same
//! answer, and 0 there makes it answer 0, its own "nothing". Zero as the type would not do: it is the first real type.
//!
//! The one caller "none" would not serve: the registration of the pack itself (the call at +0x1DEEAEA) makes an array index of what comes
//! back and writes there. On that thread, inside that call, the null goes back as it came and the title stops where it did, with a line
//! saying why.
//!
//! A stability guard: it changes nothing but that crash into an entry passed over, counted in the log (said at the 1st, 2nd, 4th, 8th...
//! time and the count as the game ends). Every site is compared with the image's bytes before anything is written; nothing is placed where
//! one differs.
//!
//! Lineage: Clancy v2.0.1 (ka1qux, `apps/clancy/src/entry_type.rs`, 438d71cd, its `CLANCY_ENTRY_TYPE_GUARD`), GPL-3.0-or-later, with its
//! tests.

use std::cell::Cell;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

/// `call 0x28CD220` (the third table's lookup) in the getter, and the getter's end behind it: `mov al, [rax+0Eh]; movzx eax, al`.
const THIRD_CALL: usize = 0x56_EDA6;
const THIRD_CALL_BYTES: [u8; 5] = [0xE8, 0x75, 0xE4, 0x35, 0x02];
const GETTER_END: usize = 0x56_EDAB;
const GETTER_END_BYTES: [u8; 6] = [0x8A, 0x40, 0x0E, 0x0F, 0xB6, 0xC0];
/// `call 0x28CD220` in the size reader, and behind it `cmp byte [rax+0Fh], 0; jne +9; xor eax, eax`.
const SIZE_CALL: usize = 0x28C_DEB8;
const SIZE_CALL_BYTES: [u8; 5] = [0xE8, 0x63, 0xF3, 0xFF, 0xFF];
const SIZE_READ: usize = 0x28C_DEBD;
const SIZE_READ_BYTES: [u8; 8] = [0x80, 0x78, 0x0F, 0x00, 0x75, 0x09, 0x31, 0xC0];
/// The module lookup's start: `cmp ecx, 0FFh; je +0Fh` (to its null answer).
const MODULE_OF: usize = 0x55A_EC90;
const MODULE_OF_BYTES: [u8; 8] = [0x81, 0xF9, 0xFF, 0x00, 0x00, 0x00, 0x74, 0x0F];
/// `call 0x258E220` for the pack itself.
const OWN_CALL: usize = 0x1DE_EAEA;
const OWN_CALL_BYTES: [u8; 5] = [0xE8, 0x31, 0xF7, 0x79, 0x00];

/// Where the getter reads the type in the third table's record, the title's "no type", and where the size reader reads whether the
/// record has a size.
const TYPE_AT: usize = 0x0E;
const NO_TYPE: u8 = 0xFF;
const SIZED_AT: usize = 0x0F;

/// A record that says "no type" and "no size", for the readers to read.
static NONE: [u8; 16] = {
    let mut record = [0; 16];
    record[TYPE_AT] = NO_TYPE;
    record
};

/// The lookup and the registration as the title has them.
static THIRD: AtomicUsize = AtomicUsize::new(0);
static REGISTER: AtomicUsize = AtomicUsize::new(0);
/// Entries answered with [`NONE`] since the start.
static PASSED: AtomicU64 = AtomicU64::new(0);

thread_local! {
    /// This thread is inside the registration of a pack itself ([`OWN_CALL`]).
    static OWN: Cell<bool> = const { Cell::new(false) };
}

/// The record the getter reads: the title's, or [`NONE`] where there is none and "none" is an answer the caller takes.
fn answer(found: usize, own: bool) -> usize {
    if found != 0 || own { found } else { NONE.as_ptr() as usize }
}

/// In place of the third table's lookup, `(pack, entry) -> record or null`.
extern "system" fn third_table(pack: usize, entry: u32) -> usize {
    // SAFETY: the function the title's call named, with its two arguments.
    let original: extern "system" fn(usize, u32) -> usize = unsafe { std::mem::transmute(THIRD.load(Ordering::Acquire)) };
    let found = original(pack, entry);
    let own = OWN.get();
    if found == 0 {
        missing(entry, own);
    }
    answer(found, own)
}

#[cold]
fn missing(entry: u32, own: bool) {
    if own {
        tracing::error!(
            "entry types: a pack of the game has no type in the pack that holds it (entry {entry}); the game cannot go on from here. A \
             damaged or changed game file is the likely cause: check the game's files"
        );
        return;
    }
    let n = PASSED.fetch_add(1, Ordering::Relaxed) + 1;
    if n.is_power_of_two() {
        tracing::warn!(
            "entry types: entry {entry} of a pack has no type in any of the game's tables; it is passed over where the game would have \
             stopped ({n} so far; said at the 1st, 2nd, 4th... time). A damaged or changed game file is the likely cause \
             (LARP_ENTRY_TYPE_GUARD=0 lets the game stop)"
        );
    }
}

/// In place of the registration of the pack itself, `(handle out, entry)`.
extern "system" fn register_own(out: usize, entry: u32) -> usize {
    // SAFETY: the function the title's call named, with its two arguments.
    let original: extern "system" fn(usize, u32) -> usize = unsafe { std::mem::transmute(REGISTER.load(Ordering::Acquire)) };
    let before = OWN.replace(true);
    let result = original(out, entry);
    OWN.set(before);
    result
}

/// Where the direct call `bytes` at `at` goes.
fn callee(at: usize, bytes: &[u8; 5]) -> usize {
    (at + 5).wrapping_add_signed(i32::from_le_bytes([bytes[1], bytes[2], bytes[3], bytes[4]]) as isize)
}

/// Places the guard in the title at `base` (build `hash`) unless `LARP_ENTRY_TYPE_GUARD` is an off word. Before the title runs.
///
/// # Safety
/// The title of build `hash` is mapped at `base`, nothing of it runs yet, and every patch of upstream's is in place.
pub unsafe fn install(hash: &str, base: usize) {
    if crate::switch::asked("LARP_ENTRY_TYPE_GUARD") == Some(false) {
        tracing::info!("entry types: a pack's entry with no type stops the game, as the title has it (LARP_ENTRY_TYPE_GUARD=0)");
        return;
    }
    if !hash.to_ascii_lowercase().starts_with(crate::KNOWN_BUILD) {
        tracing::warn!("entry types: none for this build; a pack's entry with no type stops the game");
        return;
    }
    for (at, bytes) in [(GETTER_END, &GETTER_END_BYTES[..]), (MODULE_OF, &MODULE_OF_BYTES[..]), (SIZE_READ, &SIZE_READ_BYTES[..])] {
        // SAFETY: code of this exact image, mapped at `base`; read only.
        let found = unsafe { std::slice::from_raw_parts((base + at) as *const u8, bytes.len()) };
        if found != bytes {
            tracing::warn!("entry types: the code at title+{at:#x} is {found:02x?}, not the code expected; nothing placed");
            return;
        }
    }
    // The pack's own registration first: without it "none" must not be answered.
    for (at, bytes, hook, original) in [
        (OWN_CALL, &OWN_CALL_BYTES, register_own as *const () as usize, &REGISTER),
        (THIRD_CALL, &THIRD_CALL_BYTES, third_table as *const () as usize, &THIRD),
        (SIZE_CALL, &SIZE_CALL_BYTES, third_table as *const () as usize, &THIRD),
    ] {
        original.store(callee(base + at, bytes), Ordering::Release);
        // SAFETY: a direct call of this image (`call_site` compares its bytes) to a function of the hook's signature, which the hook
        // calls; no title code runs yet.
        if let Err(e) = unsafe { csr_loader::call_site(base + at, bytes, hook) } {
            tracing::warn!("entry types: the call at title+{at:#x} not changed: {e}; a pack's entry with no type stops the game");
            return;
        }
    }
    tracing::info!("entry types: a pack's entry that no table has a type for is passed over (LARP_ENTRY_TYPE_GUARD=0 lets it stop the game)");
}

/// The entries passed over in the run, once, as the process ends.
pub(crate) fn log_exit() {
    let n = PASSED.load(Ordering::Relaxed);
    if n != 0 {
        tracing::warn!("entry types: {n} pack entries with no type passed over in this run");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The tests that set the originals, one at a time.
    static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());

    #[test]
    fn the_getter_reads_no_type_only_where_the_title_found_none() {
        // SAFETY: a record of 16 bytes, read where the getter reads it.
        let read = |record: usize| unsafe { *((record + TYPE_AT) as *const u8) };
        assert_eq!(read(answer(0, false)), NO_TYPE);
        let mut record = [0u8; 16];
        record[TYPE_AT] = 0x2A;
        let found = record.as_ptr() as usize;
        assert_eq!(answer(found, false), found);
        assert_eq!(read(answer(found, true)), 0x2A);
        // The pack itself: the title's null, so that it stops and does not write at the index "none" makes.
        assert_eq!(answer(0, true), 0);
    }

    #[test]
    fn the_calls_name_the_functions_the_notes_say() {
        assert_eq!(callee(THIRD_CALL, &THIRD_CALL_BYTES), 0x28C_D220);
        assert_eq!(callee(OWN_CALL, &OWN_CALL_BYTES), 0x258_E220);
        assert_eq!(THIRD_CALL + 5, GETTER_END);
        assert_eq!(callee(SIZE_CALL, &SIZE_CALL_BYTES), 0x28C_D220);
        assert_eq!(SIZE_CALL + 5, SIZE_READ);
        assert_eq!(SIZE_READ_BYTES[2] as usize, SIZED_AT);
        assert_eq!(NONE[SIZED_AT], 0);
        assert_eq!(GETTER_END_BYTES[2] as usize, TYPE_AT);
    }

    extern "system" fn no_record(_: usize, _: u32) -> usize {
        0
    }

    extern "system" fn registers(out: usize, entry: u32) -> usize {
        // The registration asks for the type on the same thread.
        // SAFETY: the test's own word.
        unsafe { *(out as *mut usize) = third_table(0x1000, entry) };
        7
    }

    #[test]
    fn only_the_packs_own_registration_gets_the_null() {
        let _one = ONE.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        THIRD.store(no_record as *const () as usize, Ordering::Release);
        REGISTER.store(registers as *const () as usize, Ordering::Release);
        let none = NONE.as_ptr() as usize;
        let before = PASSED.load(Ordering::Relaxed);
        assert_eq!(third_table(0x1000, 12), none);
        let mut out = usize::MAX;
        assert_eq!(register_own(&raw mut out as usize, 12), 7);
        assert_eq!(out, 0);
        // And back to "none" once it has returned; the registration's null is not counted as passed over.
        assert_eq!(third_table(0x1000, 12), none);
        assert_eq!(PASSED.load(Ordering::Relaxed), before + 2);
    }
}
