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
//! | [`reflections`] the title's reflection filters off under DLSS Ray Reconstruction, back when it stops; all seven of Beer RR's places with `LARP_RR_RAW` | placed by the renderer (`render/rr.rs`), only with Ray Reconstruction (NVIDIA) or FSR Ray Regeneration (RX 9000) on at the start; `LARP_RR_RAW` off (picture) | none: the renderer's own two places (+0x15EB674, +0x1EED726) are these |
//! | [`tree_quality`] trees above the title's own quality: the stand-in hand-over held, the detailed meshes reach further (none of it at the title's levels) | `LARP_TREE_FIX`, on | none at +0xDC576F, the 5 selector calls or the 3 drawable slots |
//! | [`view_guard`] the view finish fill's instance map probe bounded (a key the map does not hold would turn for ever) | `LARP_VIEW_FINISH_GUARD`, off (`1` leaves the entry out, `report`) | none at +0x50EB750 |
//! | [`ultra_gi`] Ultra GI: reflection tile lists kept apart after Ultra, no second upscale at Ultra, Ultra's probe atlas 16 | `LARP_REFLECTION_TILES`, `LARP_ULTRA_REFLECTION_UPSCALE`, on; `LARP_ULTRA_PROBE_ATLAS`, 16 | none at +0x1EEA9E0, +0x358D170, +0x22AEE0; upstream's Ultra ranges and probe limit (`engine/small.rs`) are other sites |
//! | [`node_lock`] a motion task's skipped half-step gives its node's lock back, a second half without its first takes it | `LARP_NODE_LOCK_PAIR`, on | none at +0x50E477F, +0x217E36, +0x50E4B88 (calls of the ask +0x50E49A0) |
//! | [`jobpool`] the frame batch context pool: a line a minute (log), more contexts (scale) | `LARP_JOBPOOL_LOG`, on; `LARP_JOBPOOL_SCALE`, 1 (off) | none at +0x5ADA160 (the pool maker's size lookup); reads the pool at +0x99AAD38 |
//! | [`title_guards`] the load workers' pool phase one at a time, the entity scan's empty slot passed over | `LARP_TITLE_GUARDS`, off (experimental) | none at +0x5247960, +0x50E7329; larp's early upload guard (+0x4E310F0) left out beside upstream's +0x4E31BB0 |
//! | [`stream_speed`] a rising texture band not limited by driving speed | `LARP_STREAM_SPEED_RULE`, unset (picture) | none at +0x4FCAB50 |
//! | [`poolfull`] an element pool's empty take returns 0 (its callers test it) instead of the `int3` at +0xC32642 | `LARP_POOL_FULL_GUARD`, on | none at +0xC32580, +0xC3263B |
//! | [`node_wait`] sleeps on a motion node's lock watched, a lock nobody gives back handed on | `LARP_NODE_WAIT_S`, 15 s (0 off) | none at its seven calls of the sleep +0x6180 |
//! | [`entry_type`] a pack entry with no type passed over with the title's "no type" instead of the read at +0x56EDAB | `LARP_ENTRY_TYPE_GUARD`, on | none at +0x56EDA6, +0x28CDEB8, +0x1DEEAEA |
//!
//! Ported from larp (`apps/larp/src/*.rs`) and SHADDER v12.0 (`cull_area`, the underwater glass's code checks), each file says its own
//! lineage, with their tests.
#![allow(clippy::missing_safety_doc)]

pub mod childguard;
pub mod cull_area;
pub mod entry_type;
pub mod job_ring;
pub mod jobpool;
pub mod jobwait;
mod loader;
pub mod native_jobs;
pub mod node_lock;
pub mod node_wait;
pub mod phasewait;
pub mod reflections;
pub mod poolfull;
pub mod spinfix;
pub mod stream_speed;
mod stubcounts;
mod switch;
pub mod tables;
pub mod title_guards;
pub mod title_opt;
mod tree_keys;
pub mod tree_quality;
pub mod ultra_gi;
pub mod underwater_glass;
pub mod view_guard;
pub mod water_order;

/// The first 16 hex digits of the supported build's BLAKE3 hash.
pub(crate) const KNOWN_BUILD: &str = "b99f876b74d4a77f";

/// The number of the frame the engine is at, as the renderer counts it ([`frames_from`]); 0 until it is given.
static FRAME: std::sync::OnceLock<fn() -> u64> = std::sync::OnceLock::new();

/// Where the watches ([`node_wait`]) read the frame count: the renderer's. Before [`install`].
pub fn frames_from(now: fn() -> u64) {
    let _ = FRAME.set(now);
}

pub(crate) fn frame() -> u64 {
    FRAME.get().map_or(0, |now| now())
}

/// Places every patch its switch asks for in the title at `base` (build `hash`, BLAKE3 hex), in larp's order. Before the title runs.
///
/// # Safety
/// The title of build `hash` is mapped at `base`, nothing of it runs yet, and every patch of upstream's is in place.
pub unsafe fn install(hash: &str, base: usize) {
    phasewait::install(hash, base);
    childguard::install(hash, base);
    // SAFETY: by contract.
    unsafe { poolfull::install(hash, base) };
    // The watch first, then the pair (larp's order): both before the title runs.
    node_wait::install(hash, base);
    node_lock::install(hash, base);
    jobpool::install(hash, base);
    // SAFETY: by contract.
    unsafe { entry_type::install(hash, base) };
    // SAFETY: by contract.
    unsafe { title_guards::install(hash, base) };
    // SAFETY: by contract.
    unsafe { stream_speed::install(hash, base) };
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
    // SAFETY (both): by contract.
    unsafe { ultra_gi::install(hash, base) };
    unsafe { tree_quality::install(hash, base) };
    // SAFETY: by contract.
    unsafe { view_guard::install(hash, base) };
}

/// The patches' figures over the whole run, once, as the process ends (`system/ending.rs` `gone`).
pub fn at_exit() {
    stubcounts::log_exit();
    ultra_gi::log_exit();
    view_guard::log_exit();
    entry_type::log_exit();
    phasewait::log_summary();
}
