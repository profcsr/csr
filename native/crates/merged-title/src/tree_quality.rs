//! `tree_quality` and `imposter_quality` above the title's own level without trees that vanish (`LARP_TREE_FIX`, on; `0` leaves the
//! title's code).
//!
//! The title has one factor for its trees (1, 1, 1.5 and 2 for its four levels, at +0x62034b8; the current one at +0x68bd138) and
//! multiplies the distance at which a tree hands over to its flat stand-in by it. The meshes keep the distances of their levels of detail
//! and end where they always did, so above the second level a tree is gone between the two. Here the hand-over stays where it is at
//! level 1 (its `vmulss` reads the title's constant 1 in place of the factor) and the factor goes to the distances between a tree's
//! meshes instead ([`factor`]): each detailed mesh is drawn 1.5 or 2 times as far, as long as it ends before the last one does
//! ([`best_fit`]). Only for the title's own trees ([`crate::tree_keys`], by the model's hash) and in every place that chooses a mesh:
//! the two selectors of the scene, the one that chooses again, the bounds' and the distances the drawables give.
//!
//! At the title's own levels (factor 1) every one of these gives what the title's code gives: the hand-over's factor is 1 either way and
//! [`factor`] is 1, so the selectors get the title's own last argument, the bounds are asked once with the title's scale, and the
//! distances are the drawables' own. So it is placed whatever the level is, and the setting can change while the game runs.
//!
//! All or none: every site is compared first, and on any refusal what was written is put back. From larp-more-better v0.8.1
//! (`apps/larp/src/run/tree_quality.rs`, "tree v10", REA, GPL-3.0-or-later), by way of tequila v0.6.0 (827e112) and larp (b538e3511d);
//! the sites read again in this build's code.

use std::sync::atomic::{AtomicUsize, Ordering};

use crate::tree_keys;

/// The supported build.
const BUILD: &str = crate::tables::BUILD;
/// The factor of the current tree quality (an `f32`).
const CURRENT: usize = 0x068b_d138;
/// The model table: the function that finds a handle's row, how many rows, the rows, the hash table's size and the table.
const LOOKUP: usize = 0x0529_0f80;
const COUNT: usize = 0x0767_65a4;
const ROWS: usize = 0x0767_65a8;
const GROUPS: usize = 0x0767_65b0;
const MAP: usize = 0x0767_65b8;
/// A constant 1 of the title's.
const ONE: usize = 0x05fc_6ed8;
/// What chooses a mesh by the distance, the pass bits of an object's bounds, and two drawables' own distances.
const SCALAR: usize = 0x000b_0760;
const BOUNDS: usize = 0x0006_dfe0;
const DRAW: usize = 0x0557_9ce0;
const DRAW_ALT: usize = 0x04ed_f2b0;
/// `vmulss xmm0, xmm0, [CURRENT]` of the hand-over's distance, and with [`ONE`].
const HANDOFF: usize = 0x00dc_576f;
const STOCK: [u8; 8] = [0xc5, 0xfa, 0x59, 0x05, 0xc1, 0x79, 0xaf, 0x05];
const FIXED: [u8; 8] = [0xc5, 0xfa, 0x59, 0x05, 0x61, 0x17, 0x20, 0x05];
/// `mov dword ptr [rsp + 48h], 1.0`: the last argument of the calls to [`SCALAR`].
const UNIT_ARG: [u8; 8] = [0xc7, 0x44, 0x24, 0x48, 0, 0, 0x80, 0x3f];

static BASE: AtomicUsize = AtomicUsize::new(0);
type Ptr = *const u8;
type Lookup = unsafe extern "win64" fn(u32) -> u32;
type Scalar = unsafe extern "win64" fn(*mut u32, *mut i32, Ptr, u32, u32, u32, f32, u32, u8, f32);
type Bounds = unsafe extern "win64" fn(Ptr, Ptr, Ptr, f32, *mut u16);
type Draw = unsafe extern "win64" fn(Ptr, *mut f32, *mut f32) -> u32;

#[inline]
unsafe fn field<T: Copy>(p: Ptr, offset: usize) -> T {
    // SAFETY: the caller's object.
    unsafe { p.add(offset).cast::<T>().read_unaligned() }
}

/// The most of `requested` (1.5 or 2) by which the distances `d` between a tree's meshes, `last` of them before the last mesh's end, can
/// grow without reaching that end; 1 for distances that make no sense.
#[inline]
fn best_fit(d: &[f32; 4], last: usize, requested: f32) -> f32 {
    if !(1..=3).contains(&last) || (requested != 1.5 && requested != 2.0) {
        return 1.0;
    }
    let mut prev = 0.0;
    for &at in &d[..=last] {
        if !at.is_finite() || at <= prev {
            return 1.0;
        }
        prev = at;
    }
    if requested == 2.0 && d[last - 1] * 2.0 < d[last] {
        2.0
    } else if d[last - 1] * 1.5 < d[last] {
        1.5
    } else {
        1.0
    }
}

/// By how much the distances of the object `obj`'s meshes grow: 1 at the title's own quality, for a model that is no tree and wherever
/// the object's records do not say what they should.
///
/// # Safety
/// `base` is the title of [`BUILD`] (or 0 with a factor that is not asked for); `obj` and `mesh` are the title's or null.
#[inline]
unsafe fn factor(base: usize, obj: Ptr, mesh: Ptr, last: u32) -> f32 {
    if last == 0 || last > 3 || mesh.is_null() || obj.is_null() || base == 0 {
        return 1.0;
    }
    // SAFETY: by contract; the title's own tables, read as its code reads them.
    unsafe {
        let k = ((base + CURRENT) as *const f32).read_volatile();
        if (k != 1.5 && k != 2.0) || field::<Ptr>(obj, 8) != mesh || u32::from(field::<u8>(obj, 0x127) & 3) != last {
            return 1.0;
        }
        let handle = field::<u32>(obj, 0x100);
        if handle & 0x3f_ffff == 0x3f_ffff {
            return 1.0;
        }
        let count = ((base + COUNT) as *const u32).read_volatile();
        let rows = ((base + ROWS) as *const Ptr).read_volatile();
        let groups = ((base + GROUPS) as *const u32).read_volatile();
        if rows.is_null() || count == 0 || count > 65535 || !groups.is_power_of_two() || ((base + MAP) as *const Ptr).read_volatile().is_null() {
            return 1.0;
        }
        let lookup: Lookup = std::mem::transmute(base + LOOKUP);
        let id = lookup(handle);
        if id >= count {
            return 1.0;
        }
        let row = rows.add(id as usize * 0xe0);
        if field::<u32>(row, 0) != handle
            || field::<u8>(row, 0x24) == 0
            || field::<u16>(row, 0x2a) != id as u16
            || tree_keys::TREES.binary_search(&field::<u64>(row, 0x10)).is_err()
        {
            return 1.0;
        }
        for i in 0..4 {
            let present = field::<usize>(mesh, 0x50 + i * 8) != 0;
            if present != (i <= last as usize) {
                return 1.0;
            }
        }
        let d = field::<[f32; 4]>(mesh, 0x70);
        best_fit(&d, last as usize, k)
    }
}

// The three calls of [`SCALAR`] pass a constant 1 as the last argument and hold the object in a register: it goes in the argument's place.
#[unsafe(naked)]
unsafe extern "win64" fn ordinary() {
    core::arch::naked_asm!("mov [rsp + 0x50], rbx", "jmp {}", sym scalar)
}

#[unsafe(naked)]
unsafe extern "win64" fn shared() {
    core::arch::naked_asm!("mov [rsp + 0x50], rdi", "jmp {}", sym scalar)
}

#[unsafe(naked)]
unsafe extern "win64" fn reselect() {
    core::arch::naked_asm!("mov [rsp + 0x50], r14", "jmp {}", sym scalar)
}

#[allow(clippy::too_many_arguments)]
unsafe extern "win64" fn scalar(index: *mut u32, fade: *mut i32, mesh: Ptr, flags: u32, shift: u32, last: u32, distance: f32, forced: u32, lock: u8, obj: Ptr) {
    let base = BASE.load(Ordering::Acquire);
    // SAFETY: placed only on the build, see `install`; the title's own call with its own arguments but the last.
    unsafe {
        let original: Scalar = std::mem::transmute(base + SCALAR);
        let k = factor(base, obj, mesh, last);
        original(index, fade, mesh, flags, shift, last, distance, forced, lock, k);
    }
}

unsafe extern "win64" fn bounds(obj: Ptr, entity: Ptr, pass: Ptr, scale: f32, mask: *mut u16) {
    let base = BASE.load(Ordering::Acquire);
    // SAFETY: as above.
    unsafe {
        let original: Bounds = std::mem::transmute(base + BOUNDS);
        let last = u32::from(field::<u8>(obj, 0x127) & 3);
        if last != 0 && scale.is_finite() && scale > 0.0 {
            let k = factor(base, obj, field(obj, 8), last);
            if k == 2.0 && (scale * 2.0).is_finite() {
                original(obj, entity, pass, scale * 2.0, mask);
                if mask.read_unaligned() & 31 != 0 {
                    return;
                }
            }
            if k >= 1.5 && (scale * 1.5).is_finite() {
                original(obj, entity, pass, scale * 1.5, mask);
                if mask.read_unaligned() & 31 != 0 {
                    return;
                }
            }
        }
        original(obj, entity, pass, scale, mask);
    }
}

unsafe extern "win64" fn distances<const RVA: usize>(obj: Ptr, out: *mut f32, fades: *mut f32) -> u32 {
    let base = BASE.load(Ordering::Acquire);
    // SAFETY: as above.
    unsafe {
        let original: Draw = std::mem::transmute(base + RVA);
        let last = original(obj, out, fades);
        if (1..=3).contains(&last) {
            let k = factor(base, obj, field(obj, 8), last);
            if k > 1.0 {
                let d = out.cast::<[f32; 4]>().read_unaligned();
                let k = best_fit(&d, last as usize, k);
                if k > 1.0 {
                    for (i, &v) in d[..last as usize].iter().enumerate() {
                        out.add(i).write_unaligned(v * k);
                    }
                }
            }
        }
        last
    }
}

fn matches(at: usize, expected: &[u8]) -> bool {
    // SAFETY: mapped image bytes of the build (or a test's memory), read only.
    unsafe { std::slice::from_raw_parts(at as Ptr, expected.len()) == expected }
}

/// Puts `old` back at `at` if something else is there.
///
/// # Safety
/// `at` is title code no thread runs yet.
unsafe fn restore(at: usize, old: &[u8]) -> Result<(), String> {
    if !matches(at, old) {
        // SAFETY: by contract.
        let now = unsafe { std::slice::from_raw_parts(at as Ptr, old.len()) }.to_vec();
        // SAFETY: by contract.
        let _ = unsafe { crate::loader::patch(at, &now, old) };
        if !matches(at, old) {
            return Err(format!("trees: could not put back title+{at:#x}"));
        }
    }
    Ok(())
}

/// Whether `LARP_TREE_FIX` leaves the fix on (the default).
fn wanted() -> bool {
    crate::switch::asked("LARP_TREE_FIX") != Some(false)
}

/// Puts the fix into the title at `base` if it is the build it is for.
///
/// # Safety
/// The title of build `hash` is mapped at `base` and none of it runs yet.
pub unsafe fn install(hash: &str, base: usize) {
    if !wanted() {
        tracing::info!("trees: their quality above the title's own is the title's (LARP_TREE_FIX=0)");
        return;
    }
    if !hash.eq_ignore_ascii_case(BUILD) {
        tracing::warn!("trees: none for this build, trees above the title's own quality stay as the title has them");
        return;
    }
    // SAFETY: by contract.
    match unsafe { install_at(base) } {
        Ok(true) => tracing::info!("trees: above the title's own quality detailed meshes reach further, the stand-ins where they were (LARP_TREE_FIX)"),
        Ok(false) => {}
        Err(e) => tracing::warn!("trees: {e}"),
    }
}

/// # Safety
/// As [`install`].
unsafe fn install_at(base: usize) -> Result<bool, String> {
    let check = |rva: usize, expected: &[u8]| matches(base + rva, expected);
    let world: &[(usize, &[u8])] = &[
        (HANDOFF, &STOCK),
        (ONE, &[0, 0, 128, 63]),
        (0x0620_34b8, &[0, 0, 128, 63, 0, 0, 128, 63, 0, 0, 192, 63, 0, 0, 0, 64]),
        (0x0556_43be, &[0x48, 0x8b, 0x15, 0xb3, 0x22, 0x11, 2]),
        (0x054e_4ae3, &[0xc5, 0xfa, 0xc2, 5, 0x34, 0x25, 0xae, 0, 1]),
    ];
    if let Some(&(at, _)) = world.iter().find(|&&(at, want)| !check(at, want)) {
        tracing::warn!("trees: unexpected code or settings at title+{at:#x}, left alone");
        return Ok(false);
    }
    let guards: &[(usize, &[u8])] = &[
        (LOOKUP, &[0x41, 0x56, 0x56, 0x57, 0x55, 0x53, 0x8b, 0x05, 0x24, 0x56, 0x3e, 0x02]),
        (SCALAR, &[0x41, 0x57, 0x41, 0x56, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53]),
        (BOUNDS, &[0x41, 0x57, 0x41, 0x56, 0x56, 0x57, 0x55, 0x53]),
        (DRAW, &[0x56, 0x57, 0x53, 0x48, 0x83, 0xec, 0x20, 0xc5]),
        (DRAW_ALT, &[0x41, 0x56, 0x56, 0x57, 0x53, 0x48, 0x83, 0xec, 0x28]),
        (0x0005_1be1, &[0x48, 0x89, 0xcb]),
        (0x0008_fe5e, &[0x48, 0x89, 0xcf]),
        (0x0509_3273, &[0x49, 0x89, 0xce]),
        (0x0005_1c76, &UNIT_ARG),
        (0x0008_ff16, &UNIT_ARG),
        (0x0509_3f36, &UNIT_ARG),
        (0x0646_d1e0, &(base + 0x04e6_56e0).to_le_bytes()),
        (0x0646_d850, &(base + 0x04e6_56e0).to_le_bytes()),
        (0x0646_deb0, &(base + 0x04ed_f480).to_le_bytes()),
    ];
    let calls = [
        (0x0005_1c8c, [0xe8, 0xcf, 0xea, 0x05, 0x00], ordinary as *const () as usize),
        (0x0008_ff2c, [0xe8, 0x2f, 0x08, 0x02, 0x00], shared as *const () as usize),
        (0x0509_3f4a, [0xe8, 0x11, 0xc8, 0x01, 0xfb], reselect as *const () as usize),
        (0x04ec_70d1, [0xe8, 0x0a, 0x6f, 0x1a, 0xfb], bounds as *const () as usize),
        (0x0557_9b17, [0xe8, 0xc4, 0x44, 0xaf, 0xfa], bounds as *const () as usize),
    ];
    let slots = [
        (0x0646_d1e8, (base + DRAW).to_le_bytes(), distances::<DRAW> as *const () as usize),
        (0x0646_d858, (base + DRAW).to_le_bytes(), distances::<DRAW> as *const () as usize),
        (0x0646_deb8, (base + DRAW_ALT).to_le_bytes(), distances::<DRAW_ALT> as *const () as usize),
    ];
    if guards.iter().any(|&(a, want)| !check(a, want)) || calls.iter().any(|(a, want, _)| !check(*a, want)) || slots.iter().any(|(a, want, _)| !check(*a, want)) {
        tracing::warn!("trees: the code that chooses meshes is not as expected, left alone");
        return Ok(false);
    }
    // The selectors' hooks read the base: it is there before any of them can be reached.
    BASE.store(base, Ordering::Release);
    let mut undo: Vec<(usize, &[u8])> = Vec::with_capacity(1 + calls.len() + slots.len());
    let placed = (|| -> Result<(), String> {
        let said = |at: usize, e: crate::loader::DetourError| format!("title+{at:#x}: {e}");
        undo.push((base + HANDOFF, &STOCK));
        // SAFETY: by contract; one whole instruction, compared, of the same length, reading the title's constant 1.
        unsafe { crate::loader::patch(base + HANDOFF, &STOCK, &FIXED) }.map_err(|e| said(HANDOFF, e))?;
        for (at, old, target) in &calls {
            undo.push((base + at, old));
            // SAFETY: by contract; a direct call compared, to a function of the same signature (the trampolines put the object in the
            // last argument's place, which the title's code fills again before every call).
            unsafe { crate::loader::call_site(base + at, old, *target) }.map_err(|e| said(*at, e))?;
        }
        for (at, old, target) in &slots {
            undo.push((base + at, old));
            // SAFETY: by contract; a function pointer of the title's data, compared, to one of the same signature.
            unsafe { crate::loader::patch(base + at, old, &target.to_le_bytes()) }.map_err(|e| said(*at, e))?;
        }
        Ok(())
    })();
    if let Err(error) = placed {
        for (at, old) in undo.into_iter().rev() {
            // SAFETY: by contract.
            unsafe { restore(at, old) }?;
        }
        BASE.store(0, Ordering::Release);
        return Err(format!("left as the title has them ({error})"));
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_trees_keys_are_the_title_own_trees_only() {
        let keys = &tree_keys::TREES;
        assert_eq!(keys.len(), 403);
        assert!(keys.windows(2).all(|a| a[0] < a[1]));
        for key in [0xd54aaff52fb779d4, 0x180d045c67d3186b, 0x864a2d1a6219793f] {
            assert!(keys.binary_search(&key).is_ok());
        }
        for proxy in [0xa8d4a1bce1a05953, 0x2d44c0310b64cae6, 0x654053d6ee2187c9] {
            assert!(keys.binary_search(&proxy).is_err());
        }
    }

    #[test]
    fn meshes_reach_further_only_while_they_end_before_the_last() {
        for (end, high, ultra) in
            [(9998.0, 1.5, 2.0), (91.0, 1.5, 2.0), (90.0, 1.5, 1.5), (80.0, 1.5, 1.5), (67.5, 1.0, 1.0), (40.0, 1.0, 1.0), (f32::NAN, 1.0, 1.0), (f32::INFINITY, 1.0, 1.0)]
        {
            let d = [18.0, 30.0, 45.0, end];
            assert_eq!(best_fit(&d, 3, 1.0), 1.0);
            assert_eq!(best_fit(&d, 3, 1.5), high);
            assert_eq!(best_fit(&d, 3, 2.0), ultra);
        }
        assert_eq!(best_fit(&[10.0, 17.0, 0.0, 0.0], 1, 2.0), 1.5);
        assert_eq!(best_fit(&[10.0, 20.0, 30.0, 0.0], 2, 2.0), 1.0);
    }

    #[test]
    fn distances_that_make_no_sense_keep_the_titles() {
        let d = [18.0, 30.0, 45.0, 9998.0];
        assert_eq!(best_fit(&d, 0, 2.0), 1.0);
        assert_eq!(best_fit(&d, 4, 2.0), 1.0);
        assert_eq!(best_fit(&d, 3, f32::NAN), 1.0);
        assert_eq!(best_fit(&[0.0, 15.0, 30.0, 9998.0], 3, 2.0), 1.0);
        assert_eq!(best_fit(&d, 3, 3.0), 1.0);
        assert_eq!(best_fit(&[18.0, 18.0, 45.0, 9998.0], 3, 2.0), 1.0);
        assert_eq!(best_fit(&[18.0, 30.0, 25.0, 9998.0], 3, 2.0), 1.0);
    }

    #[test]
    fn an_object_without_a_mesh_or_a_title_keeps_the_titles() {
        let mesh = [0u8; 0x100];
        let obj = [0u8; 0x200];
        for last in [0, 4, 9] {
            // SAFETY: this test's memory; no title (base 0).
            assert_eq!(unsafe { factor(0, obj.as_ptr(), mesh.as_ptr(), last) }, 1.0);
        }
        // SAFETY: as above.
        assert_eq!(unsafe { factor(0, std::ptr::null(), mesh.as_ptr(), 2) }, 1.0);
        // SAFETY: as above.
        assert_eq!(unsafe { factor(0, obj.as_ptr(), std::ptr::null(), 2) }, 1.0);
        // SAFETY: as above.
        assert_eq!(unsafe { factor(0, obj.as_ptr(), mesh.as_ptr(), 2) }, 1.0);
    }

    #[test]
    fn the_fixed_hand_over_reads_the_titles_constant_one() {
        assert_eq!(STOCK[..4], FIXED[..4]);
        let rel = |code: &[u8; 8]| HANDOFF + 8 + i32::from_le_bytes(code[4..].try_into().unwrap()) as isize as usize;
        assert_eq!(rel(&FIXED), ONE);
        assert_eq!(rel(&STOCK), CURRENT);
    }

    #[test]
    fn an_image_that_is_not_the_build_is_left_untouched() {
        let image = vec![0u8; 0x0770_0000];
        // SAFETY: this test's memory, nothing runs in it.
        assert!(!unsafe { install_at(image.as_ptr() as usize) }.unwrap());
        assert_eq!(BASE.load(Ordering::Acquire), 0);
        assert!(image.iter().all(|&b| b == 0));
    }
}
