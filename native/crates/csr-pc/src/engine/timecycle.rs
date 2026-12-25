//! The time of day's values for the picture, as the player turns them: the rows `tc_chromatic_aberration`, `tc_rt_reflection_roughness`,
//! `tc_gi_probe_bounce`, `tc_crystal_water`, `tc_smooth_slod_fade` and `tc_rt_bvh_distance` (each the console's unless chosen).
//!
//! Once a frame the title blends its weather and its modifiers into the frame's values, one `f32` a variable at `VALUES + 4 * id` (+0x494ca0,
//! which takes nothing and gives nothing back); the update thread's readers read them there, and the render thread's from the copy +0x229b00
//! makes of them. The function is detoured: after the title's own blend the chosen rows change their variables, so every reader sees the change
//! from the next frame on and nothing compounds (the blend writes every value anew each frame). With every row at the console's nothing is
//! written. The reflection roughness row also opens the title's cap on the roughness reflections are traced to (+0x6b4df60, two `f32`, the
//! console's 0.30 and 0.40), put back to what the title had when the row goes back to the console's.
//!
//! Each variable's place is checked against the title's table of them (+0x65d9a20: its number and the hash of its name) and the code that
//! makes the copy and reads and writes the cap, byte for byte, before anything is changed; one that does not match leaves every row doing nothing.
//!
//! After PegasusVI v3.2.0 (`crates/pegasus-game/src/timecycle.rs`, `crates/pegasus-hle/src/timecycle.rs`,
//! `apps/pegasus/src/title_hooks/timecycle.rs`; PegasusVI Contributors, GPL-3.0-or-later): its variables, their numbers and its values per
//! level, written anew here. Its film grain and vignette dials are not taken: csr has rows of its own for both. Not watched in play.
use std::sync::atomic::{AtomicU32, AtomicU64, AtomicUsize, Ordering::*};

/// The frame's blend of time of day, weather and modifiers (no arguments, nothing returned): `push rsi; sub rsp, 0x20`.
const BLEND: usize = 0x0049_4ca0;
const BLEND_ENTRY: [u8; 5] = [0x56, 0x48, 0x83, 0xec, 0x20];
/// The frame's values, by the variable's number.
const VALUES: usize = 0x0ab4_8d40;
/// How many there are.
const COUNT: usize = 1407;
/// The copy for the render thread: `sub rsp, 0x28; lea rcx, [+0xab4a400]; lea rdx, [VALUES]; mov r8d, 0x16c0`.
const COPY: usize = 0x0022_9b00;
const COPY_BYTES: [u8; 24] = [
    0x48, 0x83, 0xec, 0x28, 0x48, 0x8d, 0x0d, 0xf5, 0x08, 0x92, 0x0a, 0x48, 0x8d, 0x15, 0x2e, 0xf2, 0x91, 0x0a, 0x41, 0xb8, 0xc0, 0x16, 0x00, 0x00,
];
/// The table of the variables: 24 bytes each, its number, then the hash of its name.
const TABLE: usize = 0x065d_9a20;
const ENTRY: usize = 24;
/// The cap on the roughness reflections are traced to, and the code that reads it (`vmovsd xmm0, [cap]`) and that sets it (`vmovaps [cap], xmm0`).
const CAP: usize = 0x06b4_df60;
const CAP_READ: (usize, [u8; 8]) = (0x0358_e6db, [0xc5, 0xfb, 0x10, 0x05, 0x7d, 0xf8, 0x5b, 0x03]);
const CAP_SET: (usize, [u8; 8]) = (0x01ee_d6a4, [0xc5, 0xf8, 0x29, 0x05, 0xb4, 0x08, 0xc6, 0x04]);

/// The rows, by their place in [`DIALS`].
pub const ABERRATION: u8 = 0;
pub const ROUGHNESS: u8 = 1;
pub const PROBES: u8 = 2;
pub const WATER: u8 = 3;
pub const FADE: u8 = 4;
pub const REACH: u8 = 5;
const DIALS: usize = 6;

/// A row's variable: what the row does to its value.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Op {
    /// The value times the row's part (a row of parts: 0 to 1) or its level's factor, then held to `(least, most)`.
    Times(f32, f32),
    /// At least the level's value; a value under 0 (the title's "not set") stays.
    AtLeast,
    /// The level's value.
    Is,
}

struct Var {
    dial: u8,
    id: u16,
    name: &'static str,
    op: Op,
    /// The value at the levels high and ultra (NaN: the title's own at that level).
    levels: [f32; 2],
}

const fn var(dial: u8, id: u16, name: &'static str, op: Op, levels: [f32; 2]) -> Var {
    Var { dial, id, name, op, levels }
}

const N: f32 = f32::NAN;
const ALL: f32 = 4.0;

/// Every variable of the rows. (PegasusVI's numbers and levels.)
const VARS: [Var; 32] = [
    var(ABERRATION, 822, "chrom_aberration_coeff", Op::Times(-2.0, 2.0), [N, N]),
    var(ABERRATION, 823, "chrom_aberration_coeff2", Op::Times(-2.0, 2.0), [N, N]),
    // Reflections: their ray budget at least the title's full one, and the roughness they are traced to higher.
    var(ROUGHNESS, 96, "indirect_light_opt_reflection_ray_budget", Op::AtLeast, [1.0, 1.0]),
    var(ROUGHNESS, 97, "indirect_light_opt_reflection_ray_budget_alpha", Op::AtLeast, [1.0, 1.0]),
    var(ROUGHNESS, 98, "indirect_light_opt_reflection_ray_budget_water", Op::AtLeast, [1.0, 1.0]),
    var(ROUGHNESS, 99, "indirect_light_opt_reflection_roughness_cutoff_int_min", Op::AtLeast, [0.55, 0.85]),
    var(ROUGHNESS, 100, "indirect_light_opt_reflection_roughness_cutoff_int_max", Op::AtLeast, [0.70, 1.00]),
    var(ROUGHNESS, 101, "indirect_light_opt_reflection_roughness_cutoff_ext_min", Op::AtLeast, [0.55, 0.85]),
    var(ROUGHNESS, 102, "indirect_light_opt_reflection_roughness_cutoff_ext_max", Op::AtLeast, [0.70, 1.00]),
    var(ROUGHNESS, 103, "indirect_light_opt_reflection_roughness_cutoff_alpha_int_min", Op::AtLeast, [0.20, 0.20]),
    var(ROUGHNESS, 104, "indirect_light_opt_reflection_roughness_cutoff_alpha_int_max", Op::AtLeast, [0.30, 0.30]),
    var(ROUGHNESS, 105, "indirect_light_opt_reflection_roughness_cutoff_alpha_ext_min", Op::AtLeast, [0.20, 0.20]),
    var(ROUGHNESS, 106, "indirect_light_opt_reflection_roughness_cutoff_alpha_ext_max", Op::AtLeast, [0.30, 0.30]),
    var(ROUGHNESS, 1311, "reflection_slod_range_end", Op::AtLeast, [2000.0, 3000.0]),
    // Light gathered by the probes and bounced.
    var(PROBES, 119, "indirect_light_opt_probe_gather_rate", Op::Times(0.0, ALL), [1.5, 2.0]),
    var(PROBES, 120, "indirect_light_opt_probe_shading_rate", Op::Times(0.0, ALL), [1.5, 2.0]),
    var(PROBES, 121, "indirect_light_opt_screen_probe_ray_length_scale", Op::Times(0.0, ALL), [1.25, 1.5]),
    var(PROBES, 41, "indirect_light_multibounce_multiplier", Op::Times(0.0, 3.142), [1.15, 1.25]),
    // Water: never the low-quality way, at ultra a second refraction pass and stronger caustics.
    var(WATER, 1307, "water_rendering_low_quality", Op::Is, [0.0, 0.0]),
    var(WATER, 1252, "water_enable_second_refraction_pass", Op::Is, [N, 1.0]),
    var(WATER, 1271, "water_clip_caustic_strength", Op::Times(0.0, 2.0), [N, 1.15]),
    // The far detail levels' fade, and their reach.
    var(FADE, 1392, "slod_fade_range", Op::Is, [0.5, 1.0]),
    var(FADE, 1393, "slod_fade_power", Op::Is, [4.0, 2.5]),
    var(FADE, 1335, "lod_mult_slod1", Op::Times(0.0, 2.0), [1.15, 1.30]),
    var(FADE, 1336, "lod_mult_slod2", Op::Times(0.0, 2.0), [1.15, 1.30]),
    // How far objects are in the ray-traced scene: less falloff with the angle, people and vehicles farther.
    var(REACH, 123, "indirect_light_opt_object_bvh_angular_falloff_mult", Op::Times(0.0, ALL), [0.75, 0.5]),
    var(REACH, 124, "indirect_light_opt_dummy_object_bvh_angular_falloff_mult", Op::Times(0.0, ALL), [0.75, 0.5]),
    var(REACH, 125, "indirect_light_opt_instance_list_bvh_angular_falloff_mult", Op::Times(0.0, ALL), [0.75, 0.5]),
    var(REACH, 126, "indirect_light_opt_tree_bvh_angular_falloff_mult", Op::Times(0.0, ALL), [0.75, 0.5]),
    var(REACH, 127, "indirect_light_opt_batch_lod_bvh_angular_falloff_mult", Op::Times(0.0, ALL), [0.75, 0.5]),
    var(REACH, 128, "indirect_light_opt_vehicle_bvh_angular_falloff_mult", Op::Times(0.0, ALL), [0.75, 0.5]),
    var(REACH, 129, "indirect_light_opt_ped_bvh_angular_falloff_mult", Op::Times(0.0, ALL), [0.75, 0.5]),
];

/// More of [`VARS`]' reach row: people and vehicles' radius and detail in the ray-traced scene.
const REACH_MORE: [Var; 4] = [
    var(REACH, 130, "indirect_light_opt_vehicle_bvh_radius_mult", Op::Times(0.0, ALL), [1.5, 2.0]),
    var(REACH, 131, "indirect_light_opt_ped_bvh_radius_mult", Op::Times(0.0, ALL), [1.5, 2.0]),
    var(REACH, 132, "indirect_light_opt_vehicle_bvh_lod_mult", Op::Times(0.0, ALL), [1.5, 2.0]),
    var(REACH, 133, "indirect_light_opt_ped_bvh_lod_mult", Op::Times(0.0, ALL), [1.5, 2.0]),
];

fn vars() -> impl Iterator<Item = &'static Var> {
    VARS.iter().chain(REACH_MORE.iter())
}

/// The cap on reflections' roughness for the roughness row's levels high and ultra.
const CAPS: [(f32, f32); 2] = [(0.55, 0.70), (0.85, 1.00)];

/// The hash the title's table keeps of a variable's name (lower case, one at a time).
const fn hash(name: &str) -> u32 {
    let b = name.as_bytes();
    let (mut h, mut i) = (0u32, 0);
    while i < b.len() {
        h = h.wrapping_add(b[i].to_ascii_lowercase() as u32);
        h = h.wrapping_add(h << 10);
        h ^= h >> 6;
        i += 1;
    }
    h = h.wrapping_add(h << 3);
    h ^= h >> 11;
    h.wrapping_add(h << 15)
}

/// Each row's choice, `f32` bits; [`NOT_SET`]: the console's.
const NOT_SET: u32 = u32::MAX;
static CHOSEN: [AtomicU32; DIALS] = [const { AtomicU32::new(NOT_SET) }; DIALS];

/// The row's value (a part 0 to 1 for the aberration, else 1 high and 2 ultra); none: the console's.
pub fn set(dial: u8, value: Option<f64>) {
    if let Some(chosen) = CHOSEN.get(usize::from(dial)) {
        chosen.store(value.map(|v| v as f32).filter(|v| v.is_finite()).map_or(NOT_SET, f32::to_bits), Release);
    }
}

fn chosen(dial: u8) -> Option<f32> {
    let bits = CHOSEN[usize::from(dial)].load(Acquire);
    (bits != NOT_SET).then(|| f32::from_bits(bits))
}

/// A level row's level: 1 high, 2 ultra; none: the console's.
fn level(value: Option<f32>) -> Option<usize> {
    match value?.round() {
        v if v >= 2.0 => Some(2),
        v if v >= 1.0 => Some(1),
        _ => None,
    }
}

/// What `var` becomes for the row's `value` where the title has `live`; none: it stays.
fn changed(var: &Var, live: f32, value: Option<f32>) -> Option<f32> {
    let value = value?;
    if !live.is_finite() || !value.is_finite() {
        return None;
    }
    let made = if var.dial == ABERRATION {
        let Op::Times(least, most) = var.op else { return None };
        let part = value.clamp(0.0, 1.0);
        (part != 1.0).then(|| (live * part).clamp(least, most))?
    } else {
        let at = var.levels[level(Some(value))? - 1];
        if at.is_nan() {
            return None;
        }
        match var.op {
            Op::Times(least, most) => (at != 1.0).then(|| (live * at).clamp(least, most))?,
            Op::AtLeast if live < 0.0 => return None,
            Op::AtLeast => live.max(at),
            Op::Is => at,
        }
    };
    (made.is_finite() && made.to_bits() != live.to_bits()).then_some(made)
}

/// The rows' changes on the frame's values; how many were changed.
fn apply(values: &mut [f32], chosen: impl Fn(u8) -> Option<f32>) -> usize {
    let mut changes = 0;
    for var in vars() {
        if let Some(slot) = values.get_mut(usize::from(var.id))
            && let Some(made) = changed(var, *slot, chosen(var.dial))
        {
            *slot = made;
            changes += 1;
        }
    }
    changes
}

const fn pair(lo: f32, hi: f32) -> u64 {
    lo.to_bits() as u64 | (hi.to_bits() as u64) << 32
}

fn roughness_pair(bits: u64) -> bool {
    let (lo, hi) = (f32::from_bits(bits as u32), f32::from_bits((bits >> 32) as u32));
    bits != 0 && (0.0..=1.0).contains(&lo) && (0.0..=1.0).contains(&hi)
}

/// The reflections' cap as the roughness row wants it: the title's, kept to be put back, and what was written (0: nothing).
struct Cap {
    title: AtomicU64,
    written: AtomicU64,
}

impl Cap {
    const fn new() -> Cap {
        Cap { title: AtomicU64::new(0), written: AtomicU64::new(0) }
    }

    /// The cap at `at` for `level` (none: the console's); whether it was written. A value the title set since it was written is the title's
    /// from then on (a change of the reflections' quality in play); going back to the console's puts the title's back unless the title has
    /// set its own since.
    fn keep(&self, at: &AtomicU64, level: Option<usize>) -> bool {
        let (live, written) = (at.load(Acquire), self.written.load(Acquire));
        match level.map(|l| CAPS[l - 1]) {
            None if written == 0 => false,
            None => {
                self.written.store(0, Release);
                let title = self.title.load(Acquire);
                (title != 0 && live == written).then(|| at.store(title, Release)).is_some()
            }
            Some((lo, hi)) => {
                let want = pair(lo, hi);
                if (self.title.load(Acquire) == 0 || live != written && live != want) && roughness_pair(live) {
                    self.title.store(live, Release);
                }
                self.written.store(want, Release);
                (live != want).then(|| at.store(want, Release)).is_some()
            }
        }
    }
}

static CAP_KEPT: Cap = Cap::new();
static BASE: AtomicUsize = AtomicUsize::new(0);
static TITLES: AtomicUsize = AtomicUsize::new(0);

extern "system" fn blended() {
    // SAFETY: the function whose place this took; it takes nothing and gives nothing back.
    let title: extern "system" fn() = unsafe { std::mem::transmute(TITLES.load(Acquire)) };
    title();
    let base = BASE.load(Acquire);
    if base == 0 {
        return;
    }
    if (0..DIALS as u8).any(|d| chosen(d).is_some()) {
        // SAFETY: the frame's values in the title's data, of this build, which the update thread alone writes while this runs.
        let values = unsafe { std::slice::from_raw_parts_mut((base + VALUES) as *mut f32, COUNT) };
        apply(values, chosen);
    }
    // SAFETY: the cap, 8 bytes in the title's data, 16-aligned (`vmovaps`); one word, so the render thread never reads half of it.
    let cap = unsafe { AtomicU64::from_ptr((base + CAP) as *mut u64) };
    CAP_KEPT.keep(cap, level(chosen(ROUGHNESS)));
}

/// Why the title of this build is not as the rows know it, if it is not.
///
/// # Safety
/// The program of this build is mapped at `base`.
unsafe fn unlike(base: usize) -> Option<String> {
    // SAFETY: by contract: the title's code and its read-only table.
    let at = |rva: usize, len: usize| unsafe { std::slice::from_raw_parts((base + rva) as *const u8, len) };
    for (rva, bytes, what) in [(COPY, &COPY_BYTES[..], "the copy for the render thread"), (CAP_READ.0, &CAP_READ.1[..], "the cap's reader"), (CAP_SET.0, &CAP_SET.1[..], "the cap's setter")] {
        if at(rva, bytes.len()) != bytes {
            return Some(format!("{what} at +{rva:#x} is other code"));
        }
    }
    for var in vars() {
        let entry = at(TABLE + usize::from(var.id) * ENTRY, 8);
        let (id, named) = (u32::from_le_bytes(entry[..4].try_into().ok()?), u32::from_le_bytes(entry[4..].try_into().ok()?));
        if id != u32::from(var.id) || named != hash(var.name) {
            return Some(format!("the title's variable {} is not {}", var.id, var.name));
        }
    }
    None
}

/// Takes the place of the frame's blend; a warning and rows that do nothing if the title is not as they know it.
///
/// # Safety
/// See [`super::install`].
pub(super) unsafe fn install(base: usize) {
    // SAFETY: by contract.
    if let Some(why) = unsafe { unlike(base) } {
        tracing::warn!("the engine: time of day's rows (tc_*): {why}; they do nothing");
        return;
    }
    BASE.store(base, Release);
    // SAFETY: by contract; the entry's bytes are compared, and none of them is relative.
    if let Err(e) = unsafe { csr_loader::detour(base + BLEND, &BLEND_ENTRY, &[], blended as *const () as usize, &TITLES) } {
        BASE.store(0, Release);
        tracing::warn!("the engine: time of day's rows (tc_*) at +{BLEND:#x}: {e}; they do nothing");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_variable_is_one_of_the_title_s_and_once() {
        let mut seen = std::collections::HashSet::new();
        for var in vars() {
            assert!(usize::from(var.id) < COUNT && seen.insert(var.id), "{}", var.name);
            assert!(usize::from(var.dial) < DIALS);
        }
        assert_eq!(seen.len(), 36);
        // (The title's table at +0x65d9a20 has these, PegasusVI read them there.)
        assert_eq!(hash("postfx_noise"), hash("POSTFX_NOISE"));
        assert_ne!(hash("lod_mult_slod1"), hash("lod_mult_slod2"));
        assert_eq!(hash(""), 0);
    }

    #[test]
    fn at_the_console_s_nothing_is_written() {
        let mut values = vec![0.5f32; COUNT];
        assert_eq!(apply(&mut values, |_| None), 0);
        assert!(values.iter().all(|&v| v == 0.5));
    }

    #[test]
    fn each_row_changes_its_variables_as_its_level_says() {
        let by = |dial: u8, value: f32| move |d: u8| (d == dial).then_some(value);
        let mut values = vec![1.0f32; COUNT];
        (values[822], values[99], values[1307], values[1252], values[1271]) = (0.8, 0.9, 1.0, 0.0, 1.0);
        // The aberration by a part of it; 100% is the title's.
        assert_eq!(apply(&mut values.clone(), by(ABERRATION, 1.0)), 0);
        let mut v = values.clone();
        apply(&mut v, by(ABERRATION, 0.5));
        assert_eq!((v[822], v[823]), (0.4, 0.5));
        // Roughness: at least the level's; the title's higher values stay, its "not set" too.
        let mut v = values.clone();
        apply(&mut v, by(ROUGHNESS, 2.0));
        assert_eq!((v[99], v[100], v[103], v[1311]), (0.9, 1.0, 1.0, 3000.0));
        v[99] = -1.0;
        apply(&mut v, by(ROUGHNESS, 1.0));
        assert_eq!(v[99], -1.0);
        // Water: high keeps the second pass and the caustics as the title has them, ultra not.
        let mut v = values.clone();
        apply(&mut v, by(WATER, 1.0));
        assert_eq!((v[1307], v[1252], v[1271]), (0.0, 0.0, 1.0));
        apply(&mut v, by(WATER, 2.0));
        assert_eq!((v[1252], v[1271]), (1.0, 1.15));
        // Factors held to their range.
        let mut v = values.clone();
        v[41] = 3.0;
        apply(&mut v, by(PROBES, 2.0));
        assert_eq!((v[119], v[41]), (2.0, 3.142));
        let mut v = values.clone();
        apply(&mut v, by(REACH, 2.0));
        assert_eq!((v[123], v[130]), (0.5, 2.0));
        // Not a number from the title: left alone.
        let mut v = values.clone();
        v[1335] = f32::NAN;
        apply(&mut v, by(FADE, 1.0));
        assert!(v[1335].is_nan());
        assert_eq!((v[1392], v[1393], v[1336]), (0.5, 4.0, 1.15));
    }

    #[test]
    fn the_cap_is_the_level_s_and_the_title_s_comes_back() {
        let (kept, at) = (Cap::new(), AtomicU64::new(pair(0.3, 0.4)));
        assert!(!kept.keep(&at, None), "never chosen: nothing read or written");
        assert!(kept.keep(&at, Some(2)));
        assert_eq!(at.load(Relaxed), pair(0.85, 1.0));
        assert!(!kept.keep(&at, Some(2)), "already so");
        assert!(kept.keep(&at, None));
        assert_eq!(at.load(Relaxed), pair(0.3, 0.4));
        // The title sets its own while the row is high: that is the one put back.
        assert!(kept.keep(&at, Some(1)));
        at.store(pair(0.2, 0.3), Relaxed);
        assert!(kept.keep(&at, Some(1)));
        assert!(kept.keep(&at, None));
        assert_eq!(at.load(Relaxed), pair(0.2, 0.3));
        // Set by the title after the row went back: left alone.
        assert!(kept.keep(&at, Some(1)));
        kept.keep(&at, None);
        at.store(pair(0.25, 0.35), Relaxed);
        assert!(!kept.keep(&at, None));
        assert_eq!(at.load(Relaxed), pair(0.25, 0.35));
    }

    #[test]
    fn a_row_s_value_is_kept_and_cleared() {
        set(FADE, Some(2.0));
        assert_eq!(level(chosen(FADE)), Some(2));
        set(FADE, Some(f64::NAN));
        assert_eq!(chosen(FADE), None);
        set(FADE, None);
        assert_eq!(level(Some(0.0)), None);
    }
}
