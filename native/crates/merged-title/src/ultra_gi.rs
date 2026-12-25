//! Global illumination at Ultra, the level neither console has: three of the title's own mistakes there. (Its reach ranges and the probe
//! limit are upstream's, `csr-pc/src/engine/small.rs`; roughness ranges need nothing: the title's code takes `[1, 2]` itself where both ends
//! are equal and 1, at +0x358e8f7 and the two after it, so no division there meets a zero.)
//!
//! - **Tile lists** (`LARP_REFLECTION_TILES`, on). The reflections keep two tile lists for each of three kinds of surface, a buffer and a
//!   view each (first list at +0x876e680 and +0x876e6a0, second at +0x876e640 and +0x876e660). The title's setup of them (+0x1eea9e0,
//!   at every frame reset) makes each from the object its slot holds; at Ultra the reflections are traced on the full grid, which needs
//!   one list, and the setup writes the first list's object over the second's slot (+0x1eece61: two `mov`s, nothing given back). Once
//!   Ultra is left, the second list is made from the first one's object: one buffer for both, and the passes read the other list's tiles
//!   (reflections break into squares). And the teardown (+0x358d170) gives every slot's object back, the shared one twice (the crash
//!   after a change of reflections in play). Here, before the setup and before the teardown, a second slot that holds the first's object
//!   gets back the object the setup wrote over (it is still there: nothing gave it back), or nothing when there was none (a start at
//!   Ultra), so the setup makes it a new one and the teardown gives each object back once. At Ultra itself the setup shares them again
//!   as it always does; nothing else changes.
//! - **Upscale switch** (`LARP_ULTRA_REFLECTION_UPSCALE`, on). One byte (+0x6b4df58, 1 in the title) has the reflections' half-grid
//!   output scaled up to the screen; nothing sets it by the level (the tunables only keep it). At Ultra the output is the full grid
//!   already, and scaled up once more it leaves a grid of blue and purple dots on cars and metal every 8 pixels. Before every frame's
//!   update of the reflections (+0x22aee0) it follows the half-grid switch of the level the setup wrote at +0x6b4def4 (its row's +0x20):
//!   0 on the full grid (Ultra, and every level with the `full_reflections` row), 1 on the half grid (the title's own levels). Not while
//!   DLSS Ray Reconstruction has the title's reflection filters off ([`crate::reflections`], which keeps it 0 then).
//! - **Probe atlas** (`LARP_ULTRA_PROBE_ATLAS`, 16; `32` keeps the title's). Ultra's row (+0x6b4db50) has the radiance probes' atlas at
//!   32, every other level 16; at 32 mirrors indoors blow out in neon pink and blue. Ultra gets the others' 16.
//!
//! All of it is of this build only, each site compared before anything is written; only Ultra changes, as nothing here acts below it
//! but giving back what Ultra took. Lineage: the tile lists after vodka (`apps/larp/src/hooks.rs` `reflection_setup`, PR #5189 by
//! HabibX34 and man4red, f00685be4f) and larp-more-better v0.8.1 (`crates/larp-hle/src/rtultra.rs` `on_sr_destroy`, REA); the upscale
//! switch and the atlas from larp-more-better v0.6.2-v0.8.1 (`sync_upscale`, `apply_q3_probe_atlas`); all GPL-3.0-or-later. Written
//! anew as hooks before the title's code (no call of the title's from ours), with the sites read again in this build's code.

use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering::Relaxed};

use csr_loader::callhook::{Regs, hook_entry};

/// The supported build.
const BUILD: &str = crate::tables::BUILD;

/// The setup of the reflections' textures and buffers for the current level: `push rbp; push r15; push r14; push r13`.
const SETUP: usize = 0x01EE_A9E0;
const SETUP_ENTRY: [u8; 7] = [0x55, 0x41, 0x57, 0x41, 0x56, 0x41, 0x55];
/// Where it shares the lists: `lea rax, [first]; lea rcx, [second]; lea rsi, [second's views]` (the copies follow).
const SHARES: usize = 0x01EE_CE61;
const SHARES_CODE: [u8; 21] = [
    0x48, 0x8D, 0x05, 0x18, 0x18, 0x88, 0x06, 0x48, 0x8D, 0x0D, 0xD1, 0x17, 0x88, 0x06, 0x48, 0x8D, 0x35, 0xEA, 0x17, 0x88, 0x06,
];
/// The teardown: `push r15; push r14; push r13`.
const TEARDOWN: usize = 0x0358_D170;
const TEARDOWN_ENTRY: [u8; 6] = [0x41, 0x57, 0x41, 0x56, 0x41, 0x55];
/// The update of the reflections in every frame: `push rsi; push rbx; sub rsp, 0x28`.
const FRAME: usize = 0x0022_AEE0;
const FRAME_ENTRY: [u8; 6] = [0x56, 0x53, 0x48, 0x83, 0xEC, 0x28];
/// The setup's `mov [level], eax` (the level whose row it copies).
const LEVEL_WRITE: usize = 0x01EE_D687;
const LEVEL_WRITE_CODE: [u8; 6] = [0x89, 0x05, 0x67, 0x08, 0xC6, 0x04];

/// The level the setup chose (i32; 3 is Ultra).
const LEVEL: usize = 0x06B4_DEF4;
const ULTRA: i32 = 3;
/// The upscale switch (u8).
const UPSCALE: usize = 0x06B4_DF58;

/// The quality table: a row of 0x100 bytes for each level, the probe atlas at +0xF0 of each.
const TABLE: usize = 0x06B4_D760;
const ROW: usize = 0x100;
const ATLAS: usize = 0xF0;

/// The slots: the first list's buffers and views, the second's, `KINDS` pointers each.
const KINDS: usize = 3;
const FIRST: [usize; 2] = [0x0876_E680, 0x0876_E6A0];
const SECOND: [usize; 2] = [0x0876_E640, 0x0876_E660];
const SLOTS: usize = 2 * KINDS;

static BASE: AtomicUsize = AtomicUsize::new(0);
/// What the second slots held when last looked at, and the objects the setup wrote over that wait to be given back.
static LISTS: Mutex<Lists> = Mutex::new(Lists::new());
/// Shared slots given back, and upscale switch changes.
static SEPARATED: AtomicU32 = AtomicU32::new(0);
static SWITCHED: AtomicU32 = AtomicU32::new(0);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Lists {
    seen: [usize; SLOTS],
    own: [usize; SLOTS],
}

impl Lists {
    const fn new() -> Self {
        Lists { seen: [0; SLOTS], own: [0; SLOTS] }
    }

    /// Before the setup or the teardown: each `second` slot that holds the object of its `first` gets its own back, which is what it held
    /// the last time before the setup shared it (or nothing). How many were shared.
    fn separate(&mut self, first: &[usize; SLOTS], second: &mut [usize; SLOTS]) -> u32 {
        let mut shared = 0;
        for i in 0..SLOTS {
            if second[i] != 0 && second[i] == first[i] {
                let before = self.seen[i];
                if before != 0 && before != first[i] {
                    self.own[i] = before;
                }
                second[i] = std::mem::take(&mut self.own[i]);
                shared += 1;
            }
            self.seen[i] = second[i];
        }
        shared
    }
}

/// The slot `i` of the set at `sets` in the title at `base`.
fn slot(base: usize, sets: &[usize; 2], i: usize) -> *mut usize {
    (base + sets[i / KINDS] + (i % KINDS) * 8) as *mut usize
}

/// # Safety
/// `base` is the title of [`BUILD`]; the slots are its data, which only the setup and the teardown write, on the thread that calls this.
unsafe fn separate_at(base: usize, why: &str) {
    // SAFETY: by contract: aligned pointers in the title's data.
    let first: [usize; SLOTS] = std::array::from_fn(|i| unsafe { slot(base, &FIRST, i).read_volatile() });
    let mut second: [usize; SLOTS] = std::array::from_fn(|i| unsafe { slot(base, &SECOND, i).read_volatile() });
    let before = second;
    let shared = LISTS.lock().unwrap_or_else(|e| e.into_inner()).separate(&first, &mut second);
    for i in (0..SLOTS).filter(|&i| second[i] != before[i]) {
        // SAFETY: as above.
        unsafe { slot(base, &SECOND, i).write_volatile(second[i]) };
    }
    if shared != 0 && SEPARATED.fetch_add(shared, Relaxed) < 8 {
        tracing::info!("ultra gi: {shared} reflection tile list slots of the second list kept apart from the first's ({why}; LARP_REFLECTION_TILES)");
    }
}

unsafe extern "C" fn before_setup(_: *mut Regs) {
    // SAFETY: placed only on the build, see `install`.
    unsafe { separate_at(BASE.load(Relaxed), "the setup") };
}

unsafe extern "C" fn before_teardown(_: *mut Regs) {
    // SAFETY: as above.
    unsafe { separate_at(BASE.load(Relaxed), "the teardown") };
}

/// The half-grid switch of a row (the first kind's; the three are alike in every row).
const HALF_GRID: usize = 0x20;

/// What the upscale switch is for a level whose row's half-grid switch is `half` (`None`: a level that is no row, left alone).
fn upscale_at(half: Option<u8>) -> Option<u8> {
    half.map(|h| u8::from(h != 0))
}

/// The half-grid switch of `level`'s row, if it is one of the four.
///
/// # Safety
/// `base` is the title of [`BUILD`] (or a test's image of its table).
unsafe fn half_grid(base: usize, level: i32) -> Option<u8> {
    let level = usize::try_from(level).ok().filter(|&l| l <= ULTRA as usize)?;
    // SAFETY: by contract: the table's four rows.
    Some(unsafe { ((base + TABLE + level * ROW + HALF_GRID) as *const u8).read_volatile() })
}

unsafe extern "C" fn before_frame(_: *mut Regs) {
    // (While DLSS Ray Reconstruction has the title's filters off, the byte is its: [`crate::reflections`].)
    if crate::reflections::placed().is_some() && !crate::reflections::stock() {
        return;
    }
    let base = BASE.load(Relaxed);
    // SAFETY: the title's own two numbers of this build; a byte written whole.
    unsafe {
        let Some(want) = upscale_at(half_grid(base, ((base + LEVEL) as *const i32).read_volatile())) else { return };
        let at = (base + UPSCALE) as *mut u8;
        if at.read_volatile() != want {
            at.write_volatile(want);
            if SWITCHED.fetch_add(1, Relaxed) < 8 {
                tracing::info!("ultra gi: the reflections' upscale switch is {want} (LARP_ULTRA_REFLECTION_UPSCALE)");
            }
        }
    }
}

/// What `LARP_ULTRA_PROBE_ATLAS` asks of Ultra's probe atlas: 16 (the default, the other levels'), or `None` for the title's 32.
fn atlas_asked(value: Option<&str>) -> Option<i32> {
    match value.map(str::trim) {
        None | Some("" | "16") => Some(16),
        Some("32" | "0" | "off") => None,
        Some(other) => {
            tracing::warn!("LARP_ULTRA_PROBE_ATLAS={other:?}: 16 or 32; 16 kept");
            Some(16)
        }
    }
}

/// Writes Ultra's probe atlas as the other levels have it, if every level is as the build has them. Whether it did.
///
/// # Safety
/// `base` is the title (or a test's image of its table), nothing of it runs yet.
unsafe fn atlas(base: usize, to: i32) -> bool {
    let at = |level: usize| (base + TABLE + level * ROW + ATLAS) as *mut i32;
    // SAFETY: by contract.
    let has: [i32; 4] = std::array::from_fn(|level| unsafe { at(level).read_unaligned() });
    if has != [16, 16, 16, 32] {
        tracing::warn!("ultra gi: the probe atlases are {has:?}, not the build's; left alone (LARP_ULTRA_PROBE_ATLAS)");
        return false;
    }
    // SAFETY: by contract; the title's data, which it only reads.
    unsafe { at(3).write_unaligned(to) };
    true
}

fn code_is(base: usize, rva: usize, code: &[u8]) -> bool {
    // SAFETY: mapped image code of the build, read only.
    unsafe { std::slice::from_raw_parts((base + rva) as *const u8, code.len()) == code }
}

/// Places what the switches ask for on the supported build.
///
/// # Safety
/// The title of build `hash` is mapped at `base` and none of it runs yet.
pub unsafe fn install(hash: &str, base: usize) {
    if !hash.eq_ignore_ascii_case(BUILD) {
        tracing::warn!("ultra gi: none for this build: reflections after Ultra and Ultra's upscale stay as the title has them");
        return;
    }
    BASE.store(base, Relaxed);
    if crate::switch::asked("LARP_REFLECTION_TILES") != Some(false) {
        if !code_is(base, SHARES, &SHARES_CODE) {
            tracing::warn!("ultra gi: the setup's sharing at title+{SHARES:#x} differs; tile lists left alone (LARP_REFLECTION_TILES)");
        } else {
            // SAFETY: by contract: whole instructions at the entries, compared; the hooks read and write only the slots. (The teardown
            // first: by itself it already gives each object back once.)
            let placed = unsafe { hook_entry(base + TEARDOWN, &TEARDOWN_ENTRY, before_teardown) }
                .and_then(|()| unsafe { hook_entry(base + SETUP, &SETUP_ENTRY, before_setup) });
            match placed {
                Ok(()) => tracing::info!("ultra gi: the reflections' tile lists are kept apart after Ultra (LARP_REFLECTION_TILES=0 the title's)"),
                Err(e) => tracing::warn!("ultra gi: the reflections' tile lists not kept apart: {e}"),
            }
        }
    }
    if crate::switch::asked("LARP_ULTRA_REFLECTION_UPSCALE") != Some(false) {
        // SAFETY: the build's data.
        let upscale = unsafe { ((base + UPSCALE) as *const u8).read_volatile() };
        if upscale != 1 || !code_is(base, LEVEL_WRITE, &LEVEL_WRITE_CODE) {
            tracing::warn!(upscale, "ultra gi: the upscale switch or the level's write is not the build's; left alone (LARP_ULTRA_REFLECTION_UPSCALE)");
        } else {
            // SAFETY: as above.
            match unsafe { hook_entry(base + FRAME, &FRAME_ENTRY, before_frame) } {
                Ok(()) => tracing::info!("ultra gi: no second upscale of the reflections at Ultra (LARP_ULTRA_REFLECTION_UPSCALE=0 the title's)"),
                Err(e) => tracing::warn!("ultra gi: the frame's update at title+{FRAME:#x} not hooked: {e}"),
            }
        }
    }
    if let Some(to) = atlas_asked(std::env::var("LARP_ULTRA_PROBE_ATLAS").ok().as_deref()) {
        // SAFETY: by contract.
        if unsafe { atlas(base, to) } {
            tracing::info!("ultra gi: Ultra's probe atlas is {to}, as every other level's (LARP_ULTRA_PROBE_ATLAS=32 the title's)");
        }
    }
}

/// The counts over the whole run, at the end.
pub fn log_exit() {
    let (separated, switched) = (SEPARATED.load(Relaxed), SWITCHED.load(Relaxed));
    if separated != 0 || switched != 0 {
        tracing::info!(separated, switched, "ultra gi at exit: tile list slots kept apart, upscale switch changes");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The title's setup as the code at +0x1eecde9..+0x1eece96 has it: below Ultra each slot is made from the object it holds (a new one
    /// when it holds none, the same one again otherwise; a resized one is the same here), at Ultra the second slot gets the first's and what
    /// it held is left as it was. `made` counts the objects made.
    fn setup(first: &mut [usize; SLOTS], second: &mut [usize; SLOTS], ultra: bool, made: &mut usize) {
        let mut make = |slot: &mut usize| {
            if *slot == 0 {
                *made += 1;
                *slot = 0x1000 * *made;
            }
        };
        for i in 0..SLOTS {
            make(&mut first[i]);
            if ultra {
                second[i] = first[i];
            } else {
                make(&mut second[i]);
            }
        }
    }

    /// The teardown: every slot's object given back (counted by object) and the slot emptied.
    fn teardown(first: &mut [usize; SLOTS], second: &mut [usize; SLOTS], freed: &mut Vec<usize>) {
        for slot in first.iter_mut().chain(second.iter_mut()) {
            if *slot != 0 {
                freed.push(std::mem::take(slot));
            }
        }
    }

    #[test]
    fn after_ultra_the_second_list_has_its_own_objects_again() {
        let mut lists = Lists::new();
        let (mut first, mut second, mut made) = ([0; SLOTS], [0; SLOTS], 0);
        let mut run = |ultra: bool, lists: &mut Lists, first: &mut [usize; SLOTS], second: &mut [usize; SLOTS]| {
            let shared = lists.separate(first, second);
            setup(first, second, ultra, &mut made);
            shared
        };
        assert_eq!(run(false, &mut lists, &mut first, &mut second), 0);
        let (a, b) = (first, second);
        assert!(a.iter().all(|x| !b.contains(x)));
        for _ in 0..3 {
            // Ultra, and another reset at Ultra.
            assert_eq!(run(true, &mut lists, &mut first, &mut second), 0);
            assert_eq!(second, a);
            assert_eq!(run(true, &mut lists, &mut first, &mut second), SLOTS as u32);
            assert_eq!((first, second), (a, a));
            // Back below Ultra: the second list's own objects, not the first's.
            assert_eq!(run(false, &mut lists, &mut first, &mut second), SLOTS as u32);
            assert_eq!((first, second), (a, b));
        }
        // No object was made on the way but the first twelve.
        assert_eq!(made, 2 * SLOTS);
    }

    #[test]
    fn the_teardown_at_ultra_gives_each_object_back_once() {
        for start_at_ultra in [false, true] {
            let mut lists = Lists::new();
            let (mut first, mut second, mut made, mut freed) = ([0; SLOTS], [0; SLOTS], 0, vec![]);
            lists.separate(&first, &mut second);
            setup(&mut first, &mut second, start_at_ultra, &mut made);
            if !start_at_ultra {
                lists.separate(&first, &mut second);
                setup(&mut first, &mut second, true, &mut made);
            }
            lists.separate(&first, &mut second);
            teardown(&mut first, &mut second, &mut freed);
            let mut once = freed.clone();
            once.sort_unstable();
            once.dedup();
            assert_eq!(once.len(), freed.len(), "no object given back twice");
            assert_eq!(freed.len(), made, "every object made is given back");
            // A setup after it starts from nothing.
            lists.separate(&first, &mut second);
            setup(&mut first, &mut second, false, &mut made);
            assert!(first.iter().all(|x| !second.contains(x)));
        }
    }

    #[test]
    fn a_start_at_ultra_makes_the_second_list_when_it_is_left() {
        let mut lists = Lists::new();
        let (mut first, mut second, mut made) = ([0; SLOTS], [0; SLOTS], 0);
        lists.separate(&first, &mut second);
        setup(&mut first, &mut second, true, &mut made);
        assert_eq!(lists.separate(&first, &mut second), SLOTS as u32);
        assert_eq!(second, [0; SLOTS]);
        setup(&mut first, &mut second, false, &mut made);
        assert!(first.iter().all(|x| !second.contains(x)));
        assert_eq!(made, 2 * SLOTS);
    }

    #[test]
    fn the_slots_are_the_codes() {
        // The sharing code's three `lea`s point at the first list's buffers, the second's and the second's views.
        use iced_x86::{Decoder, DecoderOptions};
        let ip = 0x1_4000_0000 + SHARES as u64;
        let targets: Vec<u64> =
            Decoder::with_ip(64, &SHARES_CODE, ip, DecoderOptions::NONE).into_iter().map(|i| i.memory_displacement64() - 0x1_4000_0000).collect();
        assert_eq!(targets, [FIRST[0], SECOND[0], SECOND[1]].map(|t| t as u64));
        // The level's write is a `mov` to the level.
        let write = Decoder::with_ip(64, &LEVEL_WRITE_CODE, 0x1_4000_0000 + LEVEL_WRITE as u64, DecoderOptions::NONE).decode();
        assert_eq!(write.memory_displacement64() - 0x1_4000_0000, LEVEL as u64);
        // Slot addresses: three pointers a set, the sets apart.
        assert_eq!(slot(0, &SECOND, 4) as usize, SECOND[1] + 8);
        let mut sets = [FIRST, SECOND].concat();
        sets.sort_unstable();
        assert!(sets.windows(2).all(|w| w[1] - w[0] >= KINDS * 8));
    }

    #[test]
    fn the_upscale_switch_follows_the_levels_grid() {
        assert_eq!([Some(1), Some(0), None].map(upscale_at), [Some(1), Some(0), None]);
        // The build's rows: the half grid below Ultra, the full one at it; with `full_reflections` full at every level.
        let mut image = vec![0u8; TABLE + 4 * ROW];
        let base = image.as_mut_ptr() as usize;
        for level in 0..3 {
            image[TABLE + level * ROW + HALF_GRID] = 1;
        }
        // SAFETY: this test's memory.
        let switch = |level| upscale_at(unsafe { half_grid(base, level) });
        assert_eq!([-1, 0, 1, 2, 3, 4].map(switch), [None, Some(1), Some(1), Some(1), Some(0), None]);
        for level in 0..3 {
            image[TABLE + level * ROW + HALF_GRID] = 0;
        }
        assert_eq!([0, 1, 2, 3].map(switch), [Some(0); 4]);
    }

    #[test]
    fn ultras_atlas_is_written_only_over_the_builds_table() {
        let mut image = vec![0u8; TABLE + 4 * ROW];
        let base = image.as_mut_ptr() as usize;
        let at = |level: usize| TABLE + level * ROW + ATLAS;
        for (level, v) in [16, 16, 16, 32].into_iter().enumerate() {
            image[at(level)..][..4].copy_from_slice(&i32::to_le_bytes(v));
        }
        let before = image.clone();
        // SAFETY: this test's memory.
        assert!(unsafe { atlas(base, 16) });
        assert_eq!(image[at(3)..][..4], 16i32.to_le_bytes());
        image[at(3)..][..4].copy_from_slice(&32i32.to_le_bytes());
        assert!(image == before, "nothing else changes");
        image[at(1)] = 8;
        // SAFETY: as above.
        assert!(!unsafe { atlas(base, 16) });
        assert_eq!(atlas_asked(None), Some(16));
        assert_eq!(atlas_asked(Some("32")), None);
        assert_eq!(atlas_asked(Some("9")), Some(16));
    }
}
