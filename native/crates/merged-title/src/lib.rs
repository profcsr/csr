//! csr: larp's patches of the title's own code (CARRY-MERGED.md), each behind its switch with larp's default.
//!
//! Every site is compared byte for byte with the build's code before anything is written; a site that differs (another patch was there
//! first, or another build) is left as it is and said in the log. [`install`] runs after all of upstream's engine and system patches
//! (`start.rs`, just before the engine's entry), so where both would patch one site upstream's stands and ours refuses, and where
//! upstream checks a function's entry before calling it (the lock at +0x4B40) its check has passed before ours changes it.
//!
//! | Patch | Switch, default | Against upstream's patches |
//! |---|---|---|
//! | [`phasewait`] render producer's full job ring waits for room | `LARP_PHASE_QUEUE_WAIT`, on | none at its sites (+0x43C3B46, +0x43C3C7C) |
//! | [`childguard`] a child entity that is gone is skipped | `LARP_CHILD_GUARD`, on | none at +0xDAB0EE, +0xDAB157 |
//! | [`native_jobs`] four job functions as exact native code | `LARP_NATIVE_JOBS`, on | none at +0x47DC0, +0x4E53AD0, +0x55AE100, +0x54C03E0 |
//! | [`water_order`] water disturbers kept in the frame they were made for (the title's ripple/foam race) | `LARP_WATER_ORDER`, on | none at its 15 branches and +0xA8DDE0; upstream only calls the lock (+0x4B40) and unlock (+0x4D9DAB0); holds with `HUSTLER_PC_JOB_ORDER` on and off |
//! | [`jobwait`] job workers sleep on `WaitOnAddress` | `LARP_JOB_WAIT_ON_ADDRESS`, off | overlaps upstream's `HUSTLER_PC_JOB_LOOK` (`engine/jobs.rs`, the sleep call at +0x221C3BD): upstream's stands; ours places only with `HUSTLER_PC_JOB_LOOK=0` |
//! | [`spinfix`] TTAS lock, pop with `pause`, bump allocator by shifts | `LARP_SPIN_FIX`, off | upstream calls the lock (+0x4B40) and the allocator (+0x31E30), patches neither: ours placed after its checks |
//! | [`title_opt`] CAS loops to `lock xadd`, div by 4, fast scan, stream bit, prefetch | each its own switch, off | `LARP_PSO_CACHE` not placed (upstream's renderer owns the lookup at +0xB5A5D0); `LARP_FAST_SCAN_4DA9EC0` byte-checked against upstream's +0x4DA9F50 hook |
//! | [`job_ring`] the job ring's two divisions as compares | `LARP_JOB_RING`, off | none at +0x55AE4C9, +0x55AE562 |
//! | [`underwater_glass`] glass under water keeps the scene copy behind it | `LARP_UNDERWATER_GLASS`, off (picture) | none at +0x205046 or the code around it |
//! | [`cull_area`] the near-detail area's far corners in `f64` | `LARP_CULL_AREA` / F10 `cull_area`, off (not console-exact) | none at +0x55CA220 or its eight calls |
//!
//! Ported from larp (`apps/larp/src/*.rs`) and SHADDER v12.0 (`cull_area`, the underwater glass's code checks), each file says its own
//! lineage, with their tests.
#![allow(clippy::missing_safety_doc)]

pub mod childguard;
pub mod cull_area;
pub mod job_ring;
pub mod jobwait;
mod loader;
pub mod native_jobs;
pub mod phasewait;
pub mod spinfix;
mod stubcounts;
mod switch;
pub mod tables;
pub mod title_opt;
pub mod underwater_glass;
pub mod water_order;

/// Places every patch its switch asks for in the title at `base` (build `hash`, BLAKE3 hex), in larp's order. Before the title runs.
///
/// # Safety
/// The title of build `hash` is mapped at `base`, nothing of it runs yet, and every patch of upstream's is in place.
pub unsafe fn install(hash: &str, base: usize) {
    phasewait::install(hash, base);
    childguard::install(hash, base);
    native_jobs::install(hash, base);
    // SAFETY (all three): by contract. The water order goes before the spin fix, which replaces the lock it compares (larp's order).
    unsafe { water_order::install(hash, base) };
    unsafe { jobwait::install(hash, base) };
    unsafe { spinfix::install(hash, base) };
    title_opt::install(hash, base);
    job_ring::install(hash, base);
    // SAFETY (both): by contract.
    unsafe { underwater_glass::install(hash, base) };
    unsafe { cull_area::install(hash, base) };
}

/// The patches' figures over the whole run, once, as the process ends (`system/ending.rs` `gone`).
pub fn at_exit() {
    stubcounts::log_exit();
    phasewait::log_summary();
}
