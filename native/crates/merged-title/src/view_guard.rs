//! A bound on the title's fill of one view item (`LARP_VIEW_FINISH_GUARD`, off by default; `1` leaves out what would never end, `report`
//! only says it). Opt-in: it adds a lookup to every call of the fill on the job workers, a cost not measured in csr yet.
//!
//! The fill (`title+0x50EB750`, called from the view finish job's fill at `title+0x3195D`) builds the key of its object (pool, index in the
//! pool, the slot's generation), hashes it and probes the frame's instance map (u32 group count at `+0x876FC48`, groups at the pointer
//! `+0x876FC50`, 0x90 bytes a group: 16 control bytes, then 16 slots of 8 bytes, key u32 first). A match goes on to the draw-bin appends;
//! no match goes to the next group, with no test for an empty byte and no bound: a key the map does not hold keeps the job worker turning
//! for ever, everything else waits behind it and the title's watchdog ends the game at 30 s.
//!
//! The guard is a detour on the fill: before the title's probe the same key is looked up in the same map, the same way, but over every
//! group at most once (so "absent" means the title's probe would never end, as long as the map does not change meanwhile). Held: the
//! title's function runs as ever. Absent twice (the map read again for the second look): with `1` the title's function is not entered for
//! this one entry and a line names it; with `report` the line is written and the title's function runs as it does (the stall follows; if
//! it returns, the title found what the guard called absent: the must-be-zero count). Left out, one instance of one entity is missing from
//! one view for one frame: the map is made anew every frame, and an object it does not hold has no slot in this frame's instance data.
//!
//! Only for this build, the entry compared before it is written. From larp-more-better v0.8.1 (`apps/larp/src/heap_events/view_guard.rs`,
//! REA, GPL-3.0-or-later); the counts go to the log at the end of the run here, in place of its 5 s line.

use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

/// The supported build.
const BUILD: &str = crate::tables::BUILD;

/// The fill of one view item, and its first instructions (`push r15, r14, r13`; nothing RIP-relative).
const FILL: usize = 0x50E_B750;
const FILL_ENTRY: [u8; 6] = [0x41, 0x57, 0x41, 0x56, 0x41, 0x55];

/// The frame's instance map: the u32 count of groups (a power of two, used as `count - 1` mask), the u32 after it (its entries; only
/// said), the groups' address.
const MAP_COUNT: usize = 0x876_FC48;
const MAP_ENTRIES: usize = 0x876_FC4C;
const MAP_GROUPS: usize = 0x876_FC50;
const GROUP: usize = 0x90;
/// A count the title could not have made; the guard does not check then.
const MAP_MOST: u32 = 1 << 20;

/// The pools' descriptors (u64 each, by the object's pool byte), the pool byte in the object, a descriptor's stride (u32) and its
/// generation words (u64 address).
const POOLS: usize = 0xABB_E7C0;
const POOL_AT: usize = 0x30;
const STRIDE_AT: usize = 8;
const GENERATIONS_AT: usize = 0x28;
/// The key of no object.
const NO_OBJECT: u32 = 0x1FFFF;

const REPORT: usize = 1;
const ACT: usize = 2;
static MODE: AtomicUsize = AtomicUsize::new(0);
static BASE: AtomicUsize = AtomicUsize::new(0);
static ORIGINAL: AtomicUsize = AtomicUsize::new(0);

/// Since the start: keys absent (left out with `1`, would be with `report`), keys absent at the first look and held at the second, calls
/// the guard could not check (no pool descriptor, no map: passed on as they are), and keys called absent that the title's own probe then
/// found (only `report` can see it; must be zero).
static ABSENT: AtomicU64 = AtomicU64::new(0);
static SECOND_LOOK: AtomicU64 = AtomicU64::new(0);
static UNCHECKED: AtomicU64 = AtomicU64::new(0);
static FOUND_AFTER_ABSENT: AtomicU64 = AtomicU64::new(0);

/// # Safety
/// `address` is readable for a `T`.
unsafe fn load<T: Copy>(address: usize) -> T {
    // SAFETY: by contract.
    unsafe { (address as *const T).read_unaligned() }
}

/// A title global, which other threads may store meanwhile.
///
/// # Safety
/// `address` is a global of the title's image, aligned for a `T`.
unsafe fn global<T: Copy>(address: usize) -> T {
    // SAFETY: by contract.
    unsafe { (address as *const T).read_volatile() }
}

/// The object's key as the fill forms it, with what it is made of: pool byte, index, generation word. `None` where the title's own code
/// would fault (no descriptor, a stride of 0, no generation words): the guard passes such a call on unchecked.
///
/// # Safety
/// `object` is 0 or the object the title passed to the fill, in the image at `base`.
unsafe fn key_of(base: usize, object: usize) -> Option<(u32, u8, u32, u32)> {
    if object == 0 {
        return Some((NO_OBJECT, 0, 0, 0));
    }
    // SAFETY: by contract; each descriptor field read only when the descriptor is not 0, the generation word only when its array is not 0.
    unsafe {
        let pool: u8 = load(object + POOL_AT);
        let descriptor: usize = global(base + POOLS + size_of::<u64>() * pool as usize);
        if descriptor == 0 {
            return None;
        }
        let first: usize = load(descriptor);
        let stride = u64::from(load::<u32>(descriptor + STRIDE_AT));
        let generations: usize = load(descriptor + GENERATIONS_AT);
        if stride == 0 || generations == 0 {
            return None;
        }
        let index = (object.wrapping_sub(first) as u64 / stride) as u32 & 0x1FFFF;
        let word: u32 = load(generations + size_of::<u32>() * index as usize);
        Some((index | (u32::from(pool) & 0x1F) << 17 | (word & 0x7FE_0000) << 5, pool, index, word))
    }
}

/// The map's hash of a key.
fn hash(key: u32) -> u32 {
    let mut h = (key ^ key >> 16).wrapping_mul(0x85EB_CA6B);
    h = (h ^ h >> 13).wrapping_mul(0xC2B2_AE35);
    h ^ h >> 16
}

/// Whether the map of `count` groups at `groups` holds `key`: `None` when there is no map to ask. Probed as the fill probes it (tag = the
/// hash's low 7 bits against the 16 control bytes, the slot's key on a tag match, then the next group), but over every group at most once.
///
/// # Safety
/// `groups` holds `count` groups of [`GROUP`] bytes (or `count` is 0 or above [`MAP_MOST`], or `groups` 0).
unsafe fn held_in(count: u32, groups: usize, key: u32) -> Option<bool> {
    use core::arch::x86_64::{_mm_cmpeq_epi8, _mm_loadu_si128, _mm_movemask_epi8, _mm_set1_epi8};
    if count == 0 || count > MAP_MOST || groups == 0 {
        return None;
    }
    let mask = count - 1;
    let h = hash(key);
    // SAFETY: SSE2 is in every x86_64; each group read only inside the count, by contract.
    unsafe {
        let tag = _mm_set1_epi8((h & 0x7F) as i8);
        let mut group = h >> 7;
        // Every group the masked walk can reach, once.
        for _ in 0..count.next_power_of_two() {
            group &= mask;
            let at = groups + GROUP * group as usize;
            let mut hits = _mm_movemask_epi8(_mm_cmpeq_epi8(tag, _mm_loadu_si128(at as *const _))) as u32;
            while hits != 0 {
                let i = hits.trailing_zeros() as usize;
                if load::<u32>(at + 0x10 + 8 * i) == key {
                    return Some(true);
                }
                hits &= hits - 1;
            }
            group = group.wrapping_add(1);
        }
    }
    Some(false)
}

/// [`held_in`] the title's map.
///
/// # Safety
/// The map's globals are the title's, in the image at `base`.
unsafe fn held(base: usize, key: u32) -> Option<bool> {
    // SAFETY: by contract.
    unsafe { held_in(global(base + MAP_COUNT), global(base + MAP_GROUPS), key) }
}

/// For the line of an absent key: the generation (10 bits) of the first live slot holding the same pool and index, if any.
///
/// # Safety
/// As [`held`].
unsafe fn same_slot_generation(base: usize, key: u32) -> Option<u32> {
    // SAFETY: as in `held`.
    unsafe {
        let count: u32 = global(base + MAP_COUNT);
        let groups: usize = global(base + MAP_GROUPS);
        if count == 0 || count > MAP_MOST || groups == 0 {
            return None;
        }
        for group in 0..count as usize {
            let at = groups + GROUP * group;
            for i in 0..16 {
                if load::<u8>(at + i) & 0x80 == 0 {
                    let other: u32 = load(at + 0x10 + 8 * i);
                    if other & 0x3F_FFFF == key & 0x3F_FFFF && other != key {
                        return Some(other >> 22);
                    }
                }
            }
        }
        None
    }
}

/// In place of the fill (`ecx` the entity's u32, `rdx` the object, `r8` the entity's item for the view, `r9w` a mask, then an i16, a u8
/// and a u8 on the stack).
extern "system" fn fill(entity: u32, object: usize, item: usize, mask: u16, shade: i16, on: u8, bins: u8) {
    let at = ORIGINAL.load(Ordering::Acquire);
    // SAFETY: the function as it was, stored by the detour before the hook could be reached.
    let original: extern "system" fn(u32, usize, usize, u16, i16, u8, u8) = unsafe { std::mem::transmute(at) };
    let base = BASE.load(Ordering::Relaxed);
    // SAFETY: the object the title passed, in the image at `base`; the map the title is about to probe.
    let first = unsafe { key_of(base, object).map(|k| (k, held(base, k.0))) };
    let (key, pool, index, word) = match first {
        Some((k, Some(false))) => k,
        Some((_, Some(true))) => return original(entity, object, item, mask, shade, on, bins),
        Some((_, None)) | None => {
            UNCHECKED.fetch_add(1, Ordering::Relaxed);
            return original(entity, object, item, mask, shade, on, bins);
        }
    };
    // A second look, the map read anew: a key put in meanwhile is not left out.
    // SAFETY: as above.
    if unsafe { held(base, key) } != Some(false) {
        SECOND_LOOK.fetch_add(1, Ordering::Relaxed);
        return original(entity, object, item, mask, shade, on, bins);
    }
    let act = MODE.load(Ordering::Relaxed) == ACT;
    let n = ABSENT.fetch_add(1, Ordering::Relaxed);
    if n < 32 || n.is_power_of_two() {
        let generation = word >> 17 & 0x3FF;
        let with = |g: u32| (key & 0x3F_FFFF) | (g & 0x3FF) << 22;
        // SAFETY: as above.
        let (lower, higher, other, groups, entries) = unsafe {
            (
                held(base, with(generation.wrapping_sub(1))) == Some(true),
                held(base, with(generation + 1)) == Some(true),
                same_slot_generation(base, key),
                global::<u32>(base + MAP_COUNT),
                global::<u32>(base + MAP_ENTRIES),
            )
        };
        let verdict = match other {
            Some(g) => format!("generation differs: the map holds this pool and index under generation {g}"),
            None => "not held at all: no slot of the map holds this pool and index".to_owned(),
        };
        tracing::warn!(
            "view finish guard: the frame's instance map does not hold key {key:#010x} (object {object:#x}, pool {pool}, index {index}, \
             generation word {word:#010x} = generation {generation}, entity {entity:#x}, item {item:#x}); {verdict}; held with generation \
             one lower: {lower}, one higher: {higher}; map {groups} groups, {entries} entries; {} (case {})",
            if act { "left out: the fill is not entered for it" } else { "report: the title's fill runs as it does (its probe has no end)" },
            n + 1,
        );
    }
    if act {
        return;
    }
    original(entity, object, item, mask, shade, on, bins);
    // The title's probe returns only on a match.
    let m = FOUND_AFTER_ABSENT.fetch_add(1, Ordering::Relaxed) + 1;
    tracing::error!("view finish guard: the title's fill found key {key:#010x} that the guard called absent (must be zero: {m}); the guard's lookup is not the title's");
}

/// What `LARP_VIEW_FINISH_GUARD` asks for: nothing (unset, `0`), [`ACT`] (`1`) or [`REPORT`].
fn mode(value: Option<&str>) -> usize {
    match value.map(|v| v.trim().to_ascii_lowercase()).as_deref() {
        None | Some("" | "0" | "off" | "false" | "no") => 0,
        Some("1" | "on" | "true" | "yes") => ACT,
        Some("report") => REPORT,
        Some(other) => {
            tracing::warn!("view finish guard (LARP_VIEW_FINISH_GUARD={other}): not 0, report or 1; nothing placed");
            0
        }
    }
}

/// Places the guard if the switch asks for it, on the supported build.
///
/// # Safety
/// The title of build `hash` is mapped at `base` and none of it runs yet.
pub unsafe fn install(hash: &str, base: usize) {
    let asked = mode(std::env::var("LARP_VIEW_FINISH_GUARD").ok().as_deref());
    if asked == 0 {
        return;
    }
    let name = if asked == ACT { "1" } else { "report" };
    if !hash.eq_ignore_ascii_case(BUILD) {
        tracing::warn!("view finish guard (LARP_VIEW_FINISH_GUARD={name}): none for this build, nothing placed");
        return;
    }
    BASE.store(base, Ordering::Relaxed);
    // SAFETY: by contract; the entry bytes are compared by the detour, and the hook has the fill's signature.
    match unsafe { crate::loader::detour(base + FILL, &FILL_ENTRY, &[], fill as *const () as usize, &ORIGINAL) } {
        Ok(()) => {
            MODE.store(asked, Ordering::Relaxed);
            tracing::info!(
                "view finish guard (LARP_VIEW_FINISH_GUARD={name}): on the fill at title+{FILL:#x}, every lookup bounded to the map's groups; {}",
                if asked == ACT { "a key the map does not hold is left out (one instance, one view, one frame)" } else { "report only" }
            );
        }
        Err(e) => tracing::warn!("view finish guard (LARP_VIEW_FINISH_GUARD={name}): the fill at title+{FILL:#x} not hooked: {e}; nothing changed"),
    }
}

/// The counts over the whole run, at the end (when it was placed).
pub fn log_exit() {
    if MODE.load(Ordering::Relaxed) != 0 {
        tracing::info!(
            absent = ABSENT.load(Ordering::Relaxed),
            second_look = SECOND_LOOK.load(Ordering::Relaxed),
            unchecked = UNCHECKED.load(Ordering::Relaxed),
            found_after_absent = FOUND_AFTER_ABSENT.load(Ordering::Relaxed),
            "view finish guard at exit: keys absent, held at a second look, not checked, found by the title after (must be zero)"
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A map of `count` groups, each control byte empty (0x80) unless set.
    fn map(count: usize) -> Vec<u8> {
        let mut m = vec![0u8; count * GROUP];
        for g in 0..count {
            m[g * GROUP..g * GROUP + 16].fill(0x80);
        }
        m
    }

    /// Puts `key` where the title's probe looks first for it.
    fn put(m: &mut [u8], count: u32, key: u32, slot: usize) {
        let h = hash(key);
        let group = ((h >> 7) & (count - 1)) as usize;
        m[group * GROUP + slot] = (h & 0x7F) as u8;
        m[group * GROUP + 0x10 + 8 * slot..][..4].copy_from_slice(&key.to_le_bytes());
    }

    #[test]
    fn a_key_is_found_where_the_title_finds_it_and_an_absent_one_ends() {
        let count = 8u32;
        let mut m = map(count as usize);
        put(&mut m, count, 0x1234_5678, 3);
        let groups = m.as_ptr() as usize;
        // SAFETY: this test's map of `count` groups.
        unsafe {
            assert_eq!(held_in(count, groups, 0x1234_5678), Some(true));
            assert_eq!(held_in(count, groups, 0x1234_5679), Some(false), "absent: the walk ends after every group once");
            assert_eq!(held_in(0, groups, 1), None);
            assert_eq!(held_in(MAP_MOST + 1, groups, 1), None);
            assert_eq!(held_in(count, 0, 1), None);
        }
        // A key in the next group (its first was full of other tags) is found too.
        let mut m = map(count as usize);
        let key = 0x0BAD_F00D;
        let h = hash(key);
        let next = (((h >> 7) + 1) & (count - 1)) as usize;
        m[next * GROUP] = (h & 0x7F) as u8;
        m[next * GROUP + 0x10..][..4].copy_from_slice(&key.to_le_bytes());
        // SAFETY: as above.
        assert_eq!(unsafe { held_in(count, m.as_ptr() as usize, key) }, Some(true));
    }

    #[test]
    fn the_hash_is_murmurs_finaliser() {
        assert_eq!(hash(0), 0);
        assert_eq!(hash(1), 0x514E_28B7);
    }

    #[test]
    fn the_switch_is_off_unless_asked() {
        assert_eq!(mode(None), 0);
        assert_eq!(mode(Some("0")), 0);
        assert_eq!(mode(Some(" 1 ")), ACT);
        assert_eq!(mode(Some("report")), REPORT);
        assert_eq!(mode(Some("maybe")), 0);
    }
}
