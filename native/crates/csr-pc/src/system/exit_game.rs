//! csr: the title's own Exit Game row in its pause menu, shown and answered (`LARP_EXIT_GAME`, on; `0` leaves the menu as it is).
//!
//! The pause menu has an Exit row that the title shows only where its platform test says so (never here): when the menu's provider opens,
//! it passes that test's answer in `dl` to the row's visibility setter (`mov edx, r14d; call` at +0x2356CC2, the setter at +0x23AD380
//! adds 12 to the member and jumps to the title's notifying bool setter). The `mov edx, r14d` becomes `mov dl, 1; nop`: the same call, the
//! same notification, every other member as it was. Choosing the row (after the title's own question) sends the script event `EXIT_GAME`
//! (hash 0xF352993A) through the event dispatcher's slot (+0x62F1010, which holds the dispatcher at +0x27DD320); the slot is pointed at a
//! function of ours that ends the game for that one event, as the window's close button does, and hands every other event on.
//!
//! Every byte this relies on (the call and its argument, the setter, the slot's pointer and the dispatcher's first instructions) is
//! compared with the build's before anything is written; nothing is changed where one differs. Changes no picture, no gate.
//!
//! Lineage: larp-more-better v0.8.1 (REA, `crates/larp-hle/src/native_pause/{mod,exitgame,offsets}.rs` and `scriptevents.rs`,
//! `LARP_EXIT_GAME`), GPL-3.0-or-later, with its tests.

use std::ffi::c_void;
use std::sync::atomic::{AtomicUsize, Ordering};

use windows_sys::Win32::System::Memory::{PAGE_EXECUTE_READWRITE, PAGE_READWRITE, VirtualProtect};

/// The script event dispatcher's slot, the dispatcher and its first instructions, and where an event's hash is in its state.
const EVENT_SLOT: usize = 0x062F_1010;
const ENTER: usize = 0x027D_D320;
const ENTER_PROLOGUE: [u8; 11] = [0x56, 0x57, 0x48, 0x83, 0xEC, 0x38, 0x48, 0x8D, 0x7C, 0x24, 0x20];
const HASH_AT: usize = 0x20;

/// The provider's call of the Exit row's visibility setter with the platform test's answer, the setter, and the call with "shown".
const EXIT_ARGUMENT: usize = 0x0235_6CC2;
const EXIT_SETTER: usize = 0x023A_D380;
const EXIT_SETTER_BYTES: [u8; 15] = [0x48, 0x83, 0xC1, 0x0C, 0x41, 0xB8, 0xD2, 0x6A, 0xC4, 0x01, 0xE9, 0xB1, 0xFE, 0xFF, 0xFF];
const EXIT_CALL: [u8; 8] = [0x44, 0x89, 0xF2, 0xE8, 0xB6, 0x66, 0x05, 0x00];
const ALWAYS_SHOW_EXIT: [u8; 8] = [0xB2, 0x01, 0x90, 0xE8, 0xB6, 0x66, 0x05, 0x00];

/// `joaat("exit_game")`, the event the row sends.
const EXIT_GAME: u32 = 0xF352_993A;

/// The dispatcher as the slot held it.
static ORIGINAL: AtomicUsize = AtomicUsize::new(0);

/// Whether `LARP_EXIT_GAME` (its value) wants the row: anything but an off word.
fn wanted(value: Option<&str>) -> bool {
    !value.is_some_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "0" | "off" | "false" | "no"))
}

/// Whether the event `hash` is ours; `end` is called for it.
fn take(hash: u32, end: impl FnOnce()) -> bool {
    if hash != EXIT_GAME {
        return false;
    }
    end();
    true
}

/// In place of the dispatcher, with the title's event state.
unsafe extern "system" fn entered(state: *mut u8) {
    // SAFETY: the slot is called with the title's live event state, whose hash is at `HASH_AT`.
    let hash = unsafe { state.add(HASH_AT).cast::<u32>().read_unaligned() };
    if take(hash, || super::ending::end("Exit Game was chosen in the pause menu")) {
        return;
    }
    let original = ORIGINAL.load(Ordering::Acquire);
    if original != 0 {
        // SAFETY: the function the slot held, called as the title would have.
        unsafe { std::mem::transmute::<usize, unsafe extern "system" fn(*mut u8)>(original)(state) };
    }
}

/// Whether the `N` bytes at `at` are `want`.
///
/// # Safety
/// `at` is readable for `N` bytes.
unsafe fn holds<const N: usize>(at: usize, want: &[u8; N]) -> bool {
    // SAFETY: by contract.
    unsafe { *(at as *const [u8; N]) == *want }
}

/// Writes `new` over `at` under a writable protection, and puts the protection back.
///
/// # Safety
/// `at` is in the title's image, `new.len()` bytes, and no title code runs.
unsafe fn write(at: usize, new: &[u8], protection: u32) -> bool {
    let mut was = 0u32;
    // SAFETY: by contract.
    unsafe {
        if VirtualProtect(at as *const c_void, new.len(), protection, &mut was) == 0 {
            return false;
        }
        std::ptr::copy_nonoverlapping(new.as_ptr(), at as *mut u8, new.len());
        let mut ignored = 0u32;
        VirtualProtect(at as *const c_void, new.len(), was, &mut ignored);
    }
    true
}

/// Shows the row and answers it, unless `LARP_EXIT_GAME` is an off word or the program is another here.
///
/// # Safety
/// The program of this build is mapped at `base` and nothing of it runs yet.
pub(crate) unsafe fn install(base: usize) {
    if !wanted(std::env::var("LARP_EXIT_GAME").ok().as_deref()) {
        return tracing::info!("pause menu: no Exit Game row (LARP_EXIT_GAME=0)");
    }
    let (slot, enter) = (base + EVENT_SLOT, base + ENTER);
    // SAFETY: addresses inside this build's mapped image, read only; the slot is an aligned pointer of its data.
    let fits = unsafe {
        holds(base + EXIT_SETTER, &EXIT_SETTER_BYTES)
            && holds(base + EXIT_ARGUMENT, &EXIT_CALL)
            && holds(enter, &ENTER_PROLOGUE)
            && (slot as *const usize).read() == enter
    };
    if !fits {
        return tracing::warn!("pause menu: no Exit Game row: the program is another one at its places");
    }
    ORIGINAL.store(enter, Ordering::Release);
    // SAFETY: the slot and the call compared above, in the image; no title code runs yet. The slot first: a row shown that nothing answers
    // would be worse than none.
    unsafe {
        if !write(slot, &(entered as *const () as usize).to_le_bytes(), PAGE_READWRITE) {
            return tracing::warn!("pause menu: no Exit Game row: the event slot cannot be written");
        }
        if !write(base + EXIT_ARGUMENT, &ALWAYS_SHOW_EXIT, PAGE_EXECUTE_READWRITE) {
            return tracing::warn!("pause menu: no Exit Game row: the menu's code cannot be written (the event is answered all the same)");
        }
    }
    tracing::info!("pause menu: Exit Game ends the game as the window's close button does (LARP_EXIT_GAME=0: no such row)");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_off_word_leaves_the_menu_alone() {
        assert!(!wanted(Some("0")));
        assert!(!wanted(Some(" off ")));
        assert!(wanted(None));
        assert!(wanted(Some("1")));
        assert!(wanted(Some("")));
    }

    #[test]
    fn only_the_exit_event_ends_the_game() {
        let mut ended = 0;
        assert!(take(EXIT_GAME, || ended += 1));
        for other in [0, 1, EXIT_GAME - 1, EXIT_GAME + 1, EXIT_GAME ^ 0x8000_0000, u32::MAX] {
            assert!(!take(other, || ended += 1), "took {other:#x}");
        }
        assert_eq!(ended, 1);
    }

    #[test]
    fn the_row_is_shown_by_the_same_call() {
        assert_eq!(&ALWAYS_SHOW_EXIT[..3], &[0xB2, 1, 0x90]);
        assert_eq!(&ALWAYS_SHOW_EXIT[3..], &EXIT_CALL[3..]);
        let target = (EXIT_ARGUMENT + 8).wrapping_add_signed(i32::from_le_bytes(EXIT_CALL[4..].try_into().unwrap()) as isize);
        assert_eq!(target, EXIT_SETTER);
        let notify = i32::from_le_bytes(EXIT_SETTER_BYTES[11..].try_into().unwrap());
        assert_eq!((EXIT_SETTER + 15).wrapping_add_signed(notify as isize), 0x023A_D240);
    }

    fn joaat_lower(text: &str) -> u32 {
        let mut h: u32 = 0;
        for b in text.bytes() {
            h = h.wrapping_add(u32::from(b.to_ascii_lowercase()));
            h = h.wrapping_add(h << 10);
            h ^= h >> 6;
        }
        h = h.wrapping_add(h << 3);
        h ^= h >> 11;
        h.wrapping_add(h << 15)
    }

    #[test]
    fn the_hash_is_the_events_name() {
        assert_eq!(joaat_lower("EXIT_GAME"), EXIT_GAME);
    }
}
