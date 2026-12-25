//! csr: the title's scene queue given room behind it, and how full it gets said (`LARP_SCENE_QUEUE_ROOM`, on; `0` leaves the queue where it
//! is). Build 1.0.2.1 only.
//!
//! The queue (`+0x940BFF0`) is an array of 0x20-byte entries, one for each thing the frame may draw. Its one append (`+0x25E6310`, a locked
//! add on the cursor) looks at no limit, and the cursor lies right behind the last of its 47,500 entries (`+0x957F170`). A scene with more
//! writes an object's address over the cursor; the compactor (`+0xD31110`) then takes that address for the queue's end and swaps 32-byte
//! blocks all the way to it, through whatever the title keeps there. The run ends much later, somewhere that has nothing to do with it.
//!
//! Before the title runs (and before any hook is placed: a detour's copy of an instruction would keep the old address) the queue moves to a
//! block of ours with room for [`ENTRIES`] (`csr_loader::move_data`); the cursor stays where it is. Nothing is left out of a frame; with
//! fewer than 47,500 entries the title does what it did, at another address. What reaches the queue, read in the build's code by Clancy's
//! author: 30 instructions by its own address (the loader finds and counts them); 17 fields that reach it from the pool in front of it
//! (`+0x93F6820`) or go back from an entry to an index by way of that pool ([`FIELDS`], [`NEGATED`]), each compared with the value it has;
//! the start-up's zeroing of every entry's second half (`+0x1F8CDE4`), left where it is (the block of ours is zeroes); the title's note of
//! the queue's address and size (`+0x8550A70`), which takes the new address with the rest. The last page of the room is not mapped for
//! access: should a scene ever fill it, the append itself faults and nothing is overwritten.
//!
//! The most entries seen are said in the log as they grow (at the compactor and the frame's reset), with the switch on or off.
//!
//! Lineage: Clancy v2.0.1 (ka1qux, `apps/clancy/src/scene_queue.rs`, cb464ac9), GPL-3.0-or-later, with its tests.

use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

/// The queue, the cursor right behind its last entry, and an entry's size.
const QUEUE: u32 = 0x940_BFF0;
const CURSOR: u32 = 0x957_F170;
const ENTRY: u32 = 0x20;
/// The entries the title has room for.
const STOCK: usize = 47_500;
const _: () = assert!((CURSOR - QUEUE) as usize == STOCK * ENTRY as usize);
/// The pool in front of the queue, and how far behind its start the queue is.
const POOL: u32 = 0x93F_6820;
const GAP: i32 = (QUEUE - POOL) as i32;
/// The instructions that address the queue by its own address.
const SITES: u32 = 30;

/// The entries there is room for: 32 MiB, 22 times the title's.
const ENTRIES: u32 = 1 << 20;
const ROOM: u32 = ENTRIES * ENTRY;
const PAGE: usize = 0x1000;

/// 32-bit fields that reach the queue from the pool, and their values: an entry, its flags at +0Ch, its word at +18h.
const FIELDS: [(u32, i32); 10] = [
    (0x10E_0D36, GAP),
    (0x10E_0D3E, GAP),
    (0x25F_5512, GAP),
    (0x25F_551A, GAP),
    (0x3D7_5901, GAP),
    (0x3D7_7276, GAP),
    (0x547_C0BF, GAP),
    (0x220_117E, GAP + 0x18),
    (0x266_B929, GAP + 0x18),
    (0x547_BFF7, GAP + 0x0C),
];
/// 32-bit fields that take the way back, from an entry to its offset.
const NEGATED: [(u32, i32); 7] = [
    (0x220_0F32, -GAP),
    (0x266_B8B4, -GAP),
    (0x3D7_58C0, -GAP),
    (0x3D7_58ED, -GAP),
    (0x3D7_71DB, -GAP),
    (0x546_C607, -GAP),
    (0x547_BF87, -GAP),
];

/// `push r14; push rsi; push rdi; push rbx`: the compactor, which takes the frame's empty entries out.
const COMPACT: usize = 0xD3_1110;
const COMPACT_ENTRY: [u8; 5] = [0x41, 0x56, 0x56, 0x57, 0x53];
/// `sub rsp, 28h; lea rcx, [the pool]`: the reset at the frame's end.
const RESET: usize = 0xE4_9D00;
const RESET_ENTRY: [u8; 11] = [0x48, 0x83, 0xEC, 0x28, 0x48, 0x8D, 0x0D, 0x15, 0xCB, 0x5A, 0x08];

/// Where the queue is, in the image or in the block of ours, and its cursor.
static AT: AtomicUsize = AtomicUsize::new(0);
static CURSOR_AT: AtomicUsize = AtomicUsize::new(0);
/// The entries there is room for.
static HOLDS: AtomicUsize = AtomicUsize::new(STOCK);
/// The most entries seen, and the most the log has said.
static MOST: AtomicU64 = AtomicU64::new(0);
static TOLD: AtomicU64 = AtomicU64::new(0);
/// The two functions as the title has them.
static COMPACTS: AtomicUsize = AtomicUsize::new(0);
static RESETS: AtomicUsize = AtomicUsize::new(0);

fn moved() -> csr_loader::Moved {
    csr_loader::Moved { rva: QUEUE, len: CURSOR - QUEUE, room: ROOM, sites: SITES, extra: &[], fields: &FIELDS, negated: &NEGATED }
}

/// Whether `LARP_SCENE_QUEUE_ROOM` (its value) leaves the queue where it is: an off word.
fn left(value: Option<&str>) -> bool {
    value.is_some_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "0" | "off" | "false" | "no"))
}

/// Gives the scene queue of the image at `base` its room, and counts its entries. Call before any hook is placed and before the title runs.
///
/// # Safety
/// The title of this build is mapped at `base`; no title code has run and no hook is placed.
pub unsafe fn room(base: usize) {
    AT.store(base + QUEUE as usize, Ordering::Release);
    CURSOR_AT.store(base + CURSOR as usize, Ordering::Release);
    if left(std::env::var("LARP_SCENE_QUEUE_ROOM").ok().as_deref()) {
        tracing::info!("scene queue: the game's own, {STOCK} entries (LARP_SCENE_QUEUE_ROOM=0)");
    } else {
        // SAFETY: by contract.
        match unsafe { csr_loader::move_data(base, &[moved()]) } {
            Ok(homes) => {
                let home = homes[0];
                fence_off(last_page(home));
                AT.store(home, Ordering::Release);
                HOLDS.store((last_page(home) - home) / ENTRY as usize, Ordering::Release);
                tracing::info!(
                    "scene queue: room for {} entries, the game's own has {STOCK} (LARP_SCENE_QUEUE_ROOM=0 leaves it)",
                    HOLDS.load(Ordering::Relaxed)
                );
            }
            Err(e) => tracing::warn!("scene queue: not moved ({e}); it has the game's own room, {STOCK} entries"),
        }
    }
    // SAFETY: by contract.
    unsafe { count(base) };
}

/// The last whole page of the room of a queue at `home`.
fn last_page(home: usize) -> usize {
    (home + ROOM as usize) / PAGE * PAGE - PAGE
}

/// Takes all access from the page at `page`.
fn fence_off(page: usize) {
    use windows_sys::Win32::System::Memory::{PAGE_NOACCESS, VirtualProtect};
    let mut old = 0;
    // SAFETY: a whole page inside the block of ours, which nothing has been given an address in yet.
    if unsafe { VirtualProtect(page as *const _, PAGE, PAGE_NOACCESS, &mut old) } == 0 {
        tracing::warn!("scene queue: the room's end is not fenced off");
    }
}

/// Counts the queue's entries where they are most: ahead of the compactor and of the reset.
///
/// # Safety
/// As [`room`].
unsafe fn count(base: usize) {
    for (rva, entry, rip, hook, original) in [
        (COMPACT, &COMPACT_ENTRY[..], &[][..], compacting as *const () as usize, &COMPACTS),
        (RESET, &RESET_ENTRY[..], &[7usize][..], resetting as *const () as usize, &RESETS),
    ] {
        // SAFETY: functions of this build with no arguments, whose entry's bytes `detour` compares: whole instructions no branch enters; no
        // title code runs yet.
        if let Err(e) = unsafe { csr_loader::detour(base + rva, entry, rip, hook, original) } {
            tracing::warn!("scene queue: not counted at title+{rva:#x}: {e}");
        }
    }
}

extern "system" fn compacting() -> usize {
    look();
    // SAFETY: the function as it was: no arguments.
    let original: extern "system" fn() -> usize = unsafe { std::mem::transmute(COMPACTS.load(Ordering::Acquire)) };
    original()
}

extern "system" fn resetting() -> usize {
    look();
    // SAFETY: the function as it was: no arguments.
    let original: extern "system" fn() -> usize = unsafe { std::mem::transmute(RESETS.load(Ordering::Acquire)) };
    original()
}

/// The entries between the queue's start and its cursor; none before the title has set the cursor.
fn entries(at: usize, cursor: usize) -> u64 {
    (cursor.saturating_sub(at) / ENTRY as usize) as u64
}

/// How many more entries than last said make a new line: twenty lines up to the title's room, few past it.
fn worth_telling(most: u64, told: u64) -> bool {
    let step = if most > STOCK as u64 { 10_000 } else { 2_500 };
    most >= told + step || (most > STOCK as u64 && told <= STOCK as u64)
}

fn look() {
    // SAFETY: a word of the title's image, written with locked adds.
    let cursor = unsafe { (*(CURSOR_AT.load(Ordering::Relaxed) as *const AtomicUsize)).load(Ordering::Relaxed) };
    let now = entries(AT.load(Ordering::Relaxed), cursor);
    if now > MOST.fetch_max(now, Ordering::Relaxed) && worth_telling(now, TOLD.load(Ordering::Relaxed)) {
        TOLD.store(now, Ordering::Relaxed);
        tell(now, HOLDS.load(Ordering::Relaxed) as u64);
    }
}

#[cold]
fn tell(most: u64, holds: u64) {
    let of = most * 100 / STOCK as u64;
    if most > holds {
        tracing::error!(
            "scene queue: the scene ran past the queue's {holds} entries and over the game's data behind it; the game will likely crash \
             (it has more room without LARP_SCENE_QUEUE_ROOM=0)"
        );
    } else if most > STOCK as u64 {
        tracing::warn!("scene queue: {most} entries in a frame, more than the {STOCK} the game has room for ({of}%); they are all in its new room");
    } else {
        tracing::info!("scene queue: the fullest so far {most} entries, {of}% of the {STOCK} the game has room for");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_room_is_the_titles_and_more_and_its_end_is_a_page_of_its_own() {
        assert_eq!(GAP, 0x1_57D0);
        // The loader keeps the address modulo 64.
        assert_eq!(QUEUE % 64, 0x30);
        let home = 0x1_5000_0030;
        let end = last_page(home);
        assert!(end.is_multiple_of(PAGE));
        assert!(end + PAGE <= home + ROOM as usize);
        assert!((end - home) / ENTRY as usize > 20 * STOCK);
        // One task for 64 entries and one for 128, of 131,071.
        const { assert!(ENTRIES / 64 + ENTRIES / 128 < 131_071 / 4) };
    }

    #[test]
    fn entries_are_counted_from_the_queues_start() {
        assert_eq!(entries(0x1000, 0), 0);
        assert_eq!(entries(0x1000, 0x1000), 0);
        assert_eq!(entries(0x1000, 0x1000 + 47_500 * 0x20), 47_500);
    }

    #[test]
    fn the_log_says_steps_and_the_titles_room_passed() {
        assert!(!worth_telling(2_499, 0));
        assert!(worth_telling(2_500, 0));
        assert!(!worth_telling(47_500, 46_000));
        assert!(worth_telling(47_501, 46_000));
        assert!(!worth_telling(50_100, 47_501));
        assert!(worth_telling(57_501, 47_501));
    }

    /// Every reference of the build's own code lands in the block of ours where it landed in the queue, and the counting hooks take
    /// (`HUSTLER_TEST_PROGRAM=<the game's exe>`, read and laid out in memory as its sections say, never run).
    #[test]
    #[ignore = "needs the game's program"]
    fn the_queue_moves_in_the_titles_program() {
        use windows_sys::Win32::System::Memory::{MEM_COMMIT, MEM_RESERVE, PAGE_READWRITE, VirtualAlloc};
        let file = std::fs::read(std::env::var_os("HUSTLER_TEST_PROGRAM").expect("HUSTLER_TEST_PROGRAM")).unwrap();
        let info = csr_pe::ImageInfo::parse(&file).unwrap();
        // SAFETY: a fresh block as large as the image.
        let base = unsafe { VirtualAlloc(std::ptr::null(), info.size_of_image as usize, MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE) } as usize;
        assert_ne!(base, 0);
        let headers = info.sections.iter().map(|s| s.file_offset as usize).filter(|&o| o != 0).min().unwrap();
        // SAFETY: the block holds the image; each part copied within it.
        unsafe {
            std::ptr::copy_nonoverlapping(file.as_ptr(), base as *mut u8, headers);
            for s in &info.sections {
                let n = s.file_size.min(s.virtual_size) as usize;
                std::ptr::copy_nonoverlapping(file.as_ptr().add(s.file_offset as usize), (base + s.rva as usize) as *mut u8, n);
            }
        }
        let read = |field: u32| {
            // SAFETY: four bytes of the copy above.
            unsafe { ((base + field as usize) as *const i32).read_unaligned() }
        };
        const LEAS: [u32; 29] = [
            0x80_D5D1, 0xD3_1124, 0xD3_11BF, 0xD3_11CE, 0xD3_1220, 0xE4_9D18, 0x25F_54CA, 0x25F_79E3, 0x25F_AE6F, 0x25F_C412, 0x25F_D432,
            0x25F_DC55, 0x25F_EA4C, 0x260_0186, 0x260_098F, 0x260_15F3, 0x260_1863, 0x260_1B7E, 0x260_263C, 0x260_2B1D, 0x267_86E7, 0x32A_EE16,
            0x32A_EE47, 0x3D7_5839, 0x3D7_7249, 0x544_CB67, 0x546_C69D, 0x547_BEA4, 0x547_BEB7,
        ];
        for at in LEAS {
            assert_eq!(at as i64 + 7 + read(at + 3) as i64, QUEUE as i64, "{at:#x}");
        }
        // SAFETY: the copy above; nothing of it runs.
        unsafe { room(base) };
        let home = AT.load(Ordering::Acquire);
        assert_ne!(home, base + QUEUE as usize, "the queue did not move");
        assert_eq!(home % 64, 0x30);
        for at in LEAS {
            assert_eq!((base + at as usize + 7) as i64 + read(at + 3) as i64, home as i64, "{at:#x}");
        }
        let pool = (base + POOL as usize) as i64;
        for (field, old) in FIELDS {
            assert_eq!(pool + read(field) as i64, home as i64 + (old - GAP) as i64, "{field:#x}");
        }
        for (field, _) in NEGATED {
            assert_eq!(home as i64 + read(field) as i64, pool, "{field:#x}");
        }
        assert_ne!(COMPACTS.load(Ordering::Acquire), 0);
        assert_ne!(RESETS.load(Ordering::Acquire), 0);
        // The recording threads' arrays move after it (`threads::recording_threads`), the queue's fields left as they are.
        let threads = csr_game::hooks::hooks(crate::title::BUILD).and_then(|h| h.subrender).expect("the build's table");
        let arrays: Vec<csr_loader::Moved> = threads
            .tables
            .iter()
            .map(|t| csr_loader::Moved { rva: t.rva as u32, len: t.len as u32, room: 2 * t.len as u32, sites: t.sites, extra: t.extra, fields: t.fields, negated: &[] })
            .collect();
        // SAFETY: the copy above; nothing runs in it.
        unsafe { csr_loader::move_data(base, &arrays) }.expect("the recording threads' arrays move");
        for (field, _) in NEGATED {
            assert_eq!(home as i64 + read(field) as i64, pool, "{field:#x}");
        }
    }

    #[test]
    fn only_an_off_word_leaves_it() {
        assert!(!left(None) && !left(Some("1")) && !left(Some("")));
        assert!(left(Some(" 0")) && left(Some("off")));
    }
}
