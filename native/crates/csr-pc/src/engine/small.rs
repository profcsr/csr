//! The small changes: one function, one jump, one number each.
use std::sync::atomic::{AtomicU32, Ordering::*};

use csr_game::hooks::Hooks;
use csr_game::settings::ScreenEffect;

/// So many levels coarser than the engine asks for are the textures of the files.
static COARSER: AtomicU32 = AtomicU32::new(0);

/// The finest `levels` levels of every texture stay in the files, near and far.
pub fn leave_out_levels(levels: u32) {
    COARSER.store(levels.min(3), Relaxed);
}

/// In place of the engine's choice of how fine a texture is wanted: 3 (the finest) to 0, one less with every threshold that its distance (squared)
/// reaches. Each is one level.
extern "system" fn level(distance: f32, thresholds: *const f32, count: u32, scale: f32) -> u32 {
    let distance = distance * scale;
    let thresholds = if count == 0 {
        &[]
    } else {
        // SAFETY: the engine's own `count` numbers.
        unsafe { std::slice::from_raw_parts(thresholds, count as usize) }
    };
    // (What cannot be compared counts as reached, as in the engine's.)
    let passed = thresholds.iter().position(|&t| t > distance).unwrap_or(thresholds.len());
    3u32.saturating_sub(passed as u32).saturating_sub(COARSER.load(Relaxed))
}

/// How far each of three kinds of reflected light reaches, for each quality of it: four numbers a kind, of which the engine divides by the difference
/// of the first two. For the finest quality, which neither console has, all of them are 1. It gets the middle one's.
/// (Found by aqu1nex, Nerr and sov87: VODKA, larp-rt-ultra; GPL-3.0.)
mod reflections {
    pub(super) const TABLE: usize = 0x06B4_D760;
    const QUALITY: usize = 0x100;
    pub(super) const KINDS: [usize; 3] = [0x80, 0x90, 0xA0];
    pub(super) const MIDDLE: usize = TABLE + QUALITY;
    pub(super) const FINEST: usize = TABLE + 3 * QUALITY;
    pub(super) const HAS: [f32; 4] = [1.0; 4];
    pub(super) const GETS: [f32; 4] = [0.75, 1.0, 0.75, 0.75];
}

/// At which qualities reflections are traced on half the grid: in each quality's row of the same table, three switches of four bytes, one a kind
/// of surface. Every quality has them on but the finest. The row `full_reflections` turns them off at the three below it: the finest's one choice,
/// none of its other costs; no code and no program changed. (Found by Beer, by way of larp-more-better and a vodka contributor, VODKA #5090;
/// vodka 0.9.0 `gi_ultra.rs` `full_reflections`, GPL-3.0-or-later.)
mod grids {
    pub(super) const HALF_GRID: usize = 0x20;
    pub(super) const HALF: [u8; 12] = [1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0];
    pub(super) const FULL: [u8; 12] = [0; 12];
}

/// The places to write [`grids::FULL`] over [`grids::HALF`] in `table` (the four qualities' rows): the three below the finest. None if a row is not
/// as shipped.
fn half_grids(table: &[u8]) -> Option<[usize; 3]> {
    use grids::*;
    let at = |row: usize| row * 0x100 + HALF_GRID;
    let is = |row: usize, grid: [u8; 12]| table.get(at(row)..at(row) + grid.len()) == Some(&grid[..]);
    ((0..3).all(|row| is(row, HALF)) && is(3, FULL)).then_some([at(0), at(1), at(2)])
}

/// # Safety
/// See [`super::install`].
unsafe fn full_reflections(base: usize) -> Result<(), String> {
    let start = base + reflections::TABLE;
    // SAFETY: the engine's own table of four rows, which nobody reads yet.
    let table = unsafe { std::slice::from_raw_parts(start as *const u8, 4 * 0x100) };
    let places = half_grids(table).ok_or("the engine: the reflections' grids are not as known")?;
    for at in places {
        // SAFETY: by contract; each row is whole by itself.
        unsafe { super::change(base, reflections::TABLE + at, &grids::HALF, &grids::FULL, "the reflections' grid") }?;
    }
    tracing::info!("the engine: reflections on the full grid at every quality (full_reflections)");
    Ok(())
}

fn bytes(numbers: [f32; 4]) -> [u8; 16] {
    let mut bytes = [0; 16];
    bytes.chunks_exact_mut(4).zip(numbers).for_each(|(to, n)| to.copy_from_slice(&n.to_le_bytes()));
    bytes
}

/// # Safety
/// See [`super::install`].
unsafe fn reflections(base: usize) -> Result<(), String> {
    use reflections::*;
    for kind in KINDS {
        // SAFETY: the engine's own table, which nobody reads yet.
        let there = |at: usize| unsafe { ((base + at + kind) as *const [u8; 16]).read_unaligned() };
        // (A program made by an older version of ours has it already.)
        if there(MIDDLE) == bytes(GETS) && there(FINEST) == bytes(GETS) {
            continue;
        }
        if there(MIDDLE) != bytes(GETS) {
            return Err(format!("the engine: how far reflected light reaches at +{:#x} is another", MIDDLE + kind));
        }
        // SAFETY: by contract.
        unsafe { super::change(base, FINEST + kind, &bytes(HAS), &bytes(GETS), "how far reflected light reaches") }?;
    }
    Ok(())
}

/// The probes that light is gathered with have two grids: rays go out from one, and the filters behind them work on another that may be finer. How
/// far apart the second one's are is the quality's own number, but no more than a limit; and the engine writes the outcome over the limit (+0x6b4dc88).
/// The limit is 32, which is what every quality has but the finest, with 8. So once the finest had been chosen the second grid stayed at 8 for good,
/// sixteen times as many probes as rays go out for: shade was dark and dotted, and frames took half as long again. The limit is a number in the code now.
/// (No console lets anybody choose while the game runs.)
mod probes {
    pub(super) const LIMIT_READ: usize = 0x01EE_803F;
    // mov r15d, [rip + ..]
    pub(super) const HAS: [u8; 7] = [0x44, 0x8B, 0x3D, 0x42, 0x5C, 0xC6, 0x04];
    // mov r15d, 32; nop
    pub(super) const GETS: [u8; 7] = [0x41, 0xBF, 32, 0, 0, 0, 0x90];
}

/// # Safety
/// See [`super::install`].
pub(super) unsafe fn install(base: usize, hooks: &'static Hooks) -> Result<(), String> {
    let band = super::known(hooks.stream_band, "the textures' levels")?;
    let turn = super::known(hooks.turn_limit, "the camera's turn")?;
    // SAFETY: by contract.
    unsafe {
        csr_loader::replace(base + band.rva, band.entry, level as *const () as usize)
            .map_err(|e| format!("the engine: the textures' levels at +{:#x}: {e}", band.rva))?;
        // It holds the camera's turn between two frames down to a few degrees, so what it says of where things moved is far too little in a fast
        // turn. (Found by SASKOMANDO: SAS CNF LARP LAUNCHER 1.4.2, GPL-3.0.)
        super::change(base, turn.rva, turn.old, turn.new, "the camera's turn")?;
        reflections(base)?;
        super::change(base, probes::LIMIT_READ, &probes::HAS, &probes::GETS, "how far apart the light's probes are")?;
    }
    if crate::settings::wanted(csr_game::settings::Target::Ours(csr_game::settings::Ours::FullReflections)) == Some(1.0) {
        // SAFETY: by contract. (Asked for and not there: said, and the rest goes on.)
        if let Err(why) = unsafe { full_reflections(base) } {
            tracing::warn!("{why}; full_reflections does nothing");
        }
    }
    if !crate::settings::screen_effect_kept(ScreenEffect::AimVignette) {
        // The dark edges when the player aims or moves fast: both jumps around them are always taken. (Found by TrustNo1 and ZiZc3, GPL-3.0; see NOTICE.md.)
        let edges = super::known(hooks.aim_vignette.as_ref(), "the dark edges")?;
        for (jump, (rva, code)) in edges.jumps().into_iter().zip(edges.guards) {
            // SAFETY: the engine's code, which nobody runs yet.
            if unsafe { std::slice::from_raw_parts((base + rva) as *const u8, code.len()) } != code {
                return Err(format!("the engine: the dark edges at +{rva:#x} are others"));
            }
            let old = &code[code.len() - 2..];
            // SAFETY: by contract: `jne` becomes `jmp` to the same place.
            unsafe { super::change(base, jump, old, &[0xEB, old[1]], "the dark edges") }?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn full_detail_changes_only_the_half_grids_below_the_finest() {
        let mut table = vec![0u8; 0x400];
        assert_eq!(half_grids(&table), None, "not as shipped");
        for row in 0..4 {
            let at = row * 0x100 + grids::HALF_GRID;
            table[at..at + 12].copy_from_slice(if row < 3 { &grids::HALF } else { &grids::FULL });
        }
        assert_eq!(half_grids(&table), Some([0x20, 0x120, 0x220]));
        assert_eq!(half_grids(&table[..0x300]), None);
        for row in 0..3 {
            let mut other = table.clone();
            other[row * 0x100 + grids::HALF_GRID + 4] ^= 1;
            assert_eq!(half_grids(&other), None, "level {row}");
        }
    }

    #[test]
    fn textures_are_as_fine_as_the_engine_asks_less_what_the_player_leaves_out() {
        let t = [100.0, 400.0, 1600.0];
        let levels = |scale| [0.0, 99.0, 100.0, 400.0, 1e9, f32::NAN].map(|d| level(d, t.as_ptr(), 3, scale));
        assert_eq!(levels(1.0), [3, 3, 2, 1, 0, 0]);
        assert_eq!(levels(4.0), [3, 2, 1, 0, 0, 0]);
        assert_eq!(level(5.0, std::ptr::null(), 0, 1.0), 3);
        leave_out_levels(1);
        assert_eq!(levels(1.0), [2, 2, 1, 0, 0, 0]);
        leave_out_levels(0);
    }

    #[test]
    fn the_finest_reflections_reach_as_far_as_the_middle_ones() {
        // (A stand-in for the program, whose table lies far in.)
        let mut image = vec![0u8; reflections::TABLE + 0x400];
        let base = image.as_mut_ptr() as usize;
        let row = |quality: usize, kind: usize| reflections::TABLE + quality * 0x100 + kind;
        for kind in reflections::KINDS {
            image[row(1, kind)..][..16].copy_from_slice(&bytes(reflections::GETS));
            image[row(3, kind)..][..16].copy_from_slice(&bytes(reflections::HAS));
        }
        let before = image.clone();
        // SAFETY: this test's own memory. (Twice: the second time there is nothing left to do.)
        unsafe { reflections(base).and_then(|()| reflections(base)) }.unwrap();
        for kind in reflections::KINDS {
            assert_eq!(image[row(3, kind)..][..16], bytes(reflections::GETS));
            image[row(3, kind)..][..16].copy_from_slice(&bytes(reflections::HAS));
        }
        assert!(image == before, "nothing else changes");
        // Another table is not touched.
        image[row(3, 0x90)] ^= 1;
        // SAFETY: as above.
        assert!(unsafe { reflections(base) }.is_err());
    }
}
