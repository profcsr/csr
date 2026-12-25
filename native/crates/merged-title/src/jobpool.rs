//! The frame task graph's pool of parallel-for batch contexts: how many the
//! title's config gives it, how many are in use, and, opt-in, more of them.
//!
//! Each batch of a parallel-for takes one context (0x9660 bytes) from a
//! lock-free free list made once at boot; the last of the batch's jobs to
//! finish gives it back. When every context is taken the next batch asserts
//! (`int3` at title+0x8F67E7, head index 0x1FFFE): a run of larp-more-better
//! died so a few seconds into a screen share, with the job workers short of
//! CPU while batches kept being started. This module does not touch that
//! site.
//!
//! - Always (`LARP_JOBPOOL_LOG=0` turns it off): a line once a minute,
//!   "job pool: N contexts, in use now X, peak Y since start", read from the
//!   pool the title made (its global, its element size, count and in-use
//!   fields; read only, on a thread of ours that looks every 10 ms, so the
//!   peak is a lower bound). A warning once when every context was taken.
//!   Nothing of the title is changed.
//! - `LARP_JOBPOOL_SCALE=<1..4>` (default 1: the title's count): the pool is
//!   made with that many times the count the title's size lookup gives, at
//!   most [`MAX_COUNT`]. The pool maker's one call of the lookup is
//!   retargeted ([`csr_loader::call_site`], which compares the call's bytes
//!   first and refuses when they differ). RAM: count x scale x 0x9660 bytes,
//!   made once at boot and kept; said in the log.
//!
//! The lookup (`sub_1450CEF40`) is the title's for every pool's size (1,326
//! calls), so it is not detoured; only the maker's call is, and only the
//! pool of the known hash is scaled.
//!
//! The guard that keeps a take on an empty pool from breaking is
//! `csr_loader`'s `frame_batch_take` (`LARP_FRAME_BATCH_GUARD`); this log
//! says how near the pool comes to it. The scale is placed after upstream's
//! patches (none at title+0x5ADA160); upstream's thread count
//! (`engine/threads.rs`) changes another structure, the engine's context
//! slot mask, not this pool.
//!
//! Lineage: larp (`apps/larp/src/jobpool.rs`, larp-amd picks155x), from
//! larp-more-better v0.8.1 82a3657af3 (GPL-3.0-or-later); the build's
//! addresses are theirs, read there from the same executable (BLAKE3
//! b99f876b...); with their tests.

use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

/// Bytes of one batch context (the maker's `mov r8d, 9660h`).
const ELEMENT_BYTES: u64 = 0x9660;
/// The most contexts a scaled pool gets: 4,096 (150 MiB). The title's limits
/// are far above it: a 17-bit index (0x1FFFE is the empty mark) and the
/// pool's u32 byte size (`count * 0x9660`, under 111,569 contexts).
const MAX_COUNT: u32 = 4096;
/// The largest scale taken.
const MAX_SCALE: u32 = 4;
/// How often the in-use count is read, and how often a line is written.
const SAMPLE_EVERY: Duration = Duration::from_millis(10);
const LINE_EVERY: Duration = Duration::from_secs(60);

/// `call sub_1450CEF40` at title+0x5ADA160, in `sub_145ADA140`: the pool
/// maker's lookup of its size.
const SIZE_LOOKUP_CALL: usize = 0x05AD_A160;
const SIZE_LOOKUP_BYTES: [u8; 5] = [0xE8, 0xDB, 0x4D, 0x5F, 0xFF];
/// The title's lookup `(table, buckets, hash, default) -> count`.
const LOOKUP: usize = 0x050C_EF40;
/// The pool's hash in the title's config, and its global (a pointer to the
/// pool) with the offsets of its element size, count and contexts in use.
const POOL_HASH: u32 = 0x2B86_8553;
const POOL_GLOBAL: usize = 0x099A_AD38;
const ELEMENT_SIZE_AT: usize = 0x8;
const COUNT_AT: usize = 0xC;
const IN_USE_AT: usize = 0x10;

/// The title's lookup, as the maker's call is retargeted past it.
static LOOKUP_AT: AtomicUsize = AtomicUsize::new(0);
static SCALE: AtomicU32 = AtomicU32::new(1);

/// `LARP_JOBPOOL_LOG`: on unless `0` (or another off word).
fn log_on(value: Option<&str>) -> bool {
    !value.is_some_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "0" | "off" | "false" | "no"))
}

/// The scale `LARP_JOBPOOL_SCALE` asks for: 1 (the title's count) when unset,
/// empty, 0 or 1; 2 to [`MAX_SCALE`]; more is taken as [`MAX_SCALE`]. `Err`
/// for anything that is not a whole number (then 1).
fn parse_scale(value: Option<&str>) -> Result<u32, String> {
    let Some(v) = value.map(str::trim).filter(|v| !v.is_empty()) else {
        return Ok(1);
    };
    match v.parse::<u32>() {
        Ok(0 | 1) => Ok(1),
        Ok(n) => Ok(n.min(MAX_SCALE)),
        Err(_) => Err(format!("LARP_JOBPOOL_SCALE={v} is not a whole number from 1 to {MAX_SCALE}")),
    }
}

/// The count the pool is made with: `count` times `scale`, at most
/// [`MAX_COUNT`], never fewer than `count`.
fn scaled(count: u32, scale: u32) -> u32 {
    count.saturating_mul(scale).min(MAX_COUNT).max(count)
}

/// MiB of `count` contexts.
fn mib(count: u32) -> f64 {
    (u64::from(count) * ELEMENT_BYTES) as f64 / f64::from(1u32 << 20)
}

/// In place of the pool maker's call of `sub_1450CEF40(table, buckets, hash,
/// default) -> count`: the lookup as it is, then, for the pool's hash, the
/// scale, said once with its memory.
extern "system" fn size_looked_up(table: usize, buckets: u32, hash: u32, default: u32) -> u32 {
    // SAFETY: the title's lookup, with its own arguments.
    let lookup: extern "system" fn(usize, u32, u32, u32) -> u32 = unsafe { std::mem::transmute(LOOKUP_AT.load(Ordering::Acquire)) };
    let count = lookup(table, buckets, hash, default);
    if hash != POOL_HASH {
        return count;
    }
    let scale = SCALE.load(Ordering::Relaxed);
    let made = scaled(count, scale);
    tracing::info!(
        "job pool: the title's config gives the frame task graph's batch contexts {count} ({:.1} MiB, default {default}); made \
         with {made} ({:.1} MiB; LARP_JOBPOOL_SCALE={scale})",
        mib(count),
        mib(made),
    );
    made
}

/// The pool's numbers, read from the title: its element size, its count and
/// the contexts in use. `None` before boot makes it or after shutdown frees
/// it.
fn read_pool(global: usize) -> Option<[u32; 3]> {
    // SAFETY: the title's global, a pointer.
    let pool = unsafe { (global as *const usize).read_volatile() };
    if pool == 0 {
        return None;
    }
    // SAFETY: the pool object the global points at (made once at boot; at
    // shutdown the global is cleared after the pool is freed, so a read in
    // that window is of memory the title's allocator still maps).
    let read = |offset: usize| unsafe { ((pool + offset) as *const u32).read_volatile() };
    Some([read(ELEMENT_SIZE_AT), read(COUNT_AT), read(IN_USE_AT)])
}

/// The in-use counts since the start.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
struct Peak {
    count: u32,
    now: u32,
    peak: u32,
    /// Samples with every context taken.
    full: u32,
}

impl Peak {
    fn sample(&mut self, count: u32, in_use: u32) {
        self.count = count;
        self.now = in_use;
        self.peak = self.peak.max(in_use);
        if count != 0 && in_use >= count {
            self.full += 1;
        }
    }

    fn text(&self) -> String {
        let full = if self.full > 0 {
            format!("; every context was taken in {} samples (the title asserts when one more is asked for)", self.full)
        } else {
            String::new()
        };
        format!(
            "job pool: {} contexts, in use now {}, peak {} since start ({:.0} % of the pool; looked at every 10 ms, so a lower \
             bound) (LARP_JOBPOOL_LOG){full}",
            self.count,
            self.now,
            self.peak,
            if self.count == 0 { 0.0 } else { f64::from(self.peak) * 100.0 / f64::from(self.count) },
        )
    }
}

/// The lines, on a thread of ours, for as long as the run (or until the pool
/// is not the object the table says: then one warning).
fn sample(global: usize) {
    let mut peak = Peak::default();
    let mut seen = false;
    let mut warned = false;
    let mut last = Instant::now();
    loop {
        match read_pool(global) {
            Some([size, ..]) if u64::from(size) != ELEMENT_BYTES => {
                tracing::warn!("job pool: the pool's element size is {size:#x}, not {ELEMENT_BYTES:#x}: not the pool the table names; no more lines");
                return;
            }
            Some([_, count, in_use]) => {
                seen = true;
                peak.sample(count, in_use);
                if peak.full > 0 && !warned {
                    warned = true;
                    tracing::warn!("{}", peak.text());
                }
            }
            // Not made yet: look less often.
            None if !seen => std::thread::sleep(Duration::from_millis(50)),
            None => {}
        }
        if last.elapsed() >= LINE_EVERY {
            if seen {
                tracing::info!("{}", peak.text());
            }
            last = Instant::now();
        }
        std::thread::sleep(SAMPLE_EVERY);
    }
}

/// Starts the log and, when asked, retargets the pool maker's size lookup, in
/// the image at `base`, if it is a build we have the pool for. Call before
/// the title runs.
pub fn install(blake3_hex: &str, base: usize) {
    let log = log_on(std::env::var("LARP_JOBPOOL_LOG").ok().as_deref());
    let scale = match parse_scale(std::env::var("LARP_JOBPOOL_SCALE").ok().as_deref()) {
        Ok(scale) => scale,
        Err(e) => {
            tracing::warn!("job pool: {e}; the pool is made as the title has it");
            1
        }
    };
    if !log && scale == 1 {
        return;
    }
    if !blake3_hex.to_ascii_lowercase().starts_with(crate::KNOWN_BUILD) {
        tracing::info!("job pool: no addresses for this build: no log, the pool is made as the title has it");
        return;
    }
    if scale > 1 {
        LOOKUP_AT.store(base + LOOKUP, Ordering::Release);
        SCALE.store(scale, Ordering::Relaxed);
        // SAFETY: the table is for this exact image (its hash), mapped at `base`; the call's
        // bytes are compared by `call_site`; the hook has the lookup's signature; no title code
        // runs yet.
        match unsafe { csr_loader::call_site(base + SIZE_LOOKUP_CALL, &SIZE_LOOKUP_BYTES, size_looked_up as *const () as usize) } {
            Ok(()) => tracing::info!(
                "job pool: the pool maker's size lookup at title+{SIZE_LOOKUP_CALL:#x} takes the count times {scale} (LARP_JOBPOOL_SCALE)"
            ),
            Err(e) => tracing::warn!(
                "job pool: the size lookup at title+{SIZE_LOOKUP_CALL:#x} is not as known ({e}): not placed, the pool is made as the title has it"
            ),
        }
    }
    if log {
        let global = base + POOL_GLOBAL;
        if let Err(e) = std::thread::Builder::new().name("csr-jobpool".into()).spawn(move || sample(global)) {
            tracing::warn!("job pool: no log lines: {e}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_log_is_on_unless_turned_off() {
        assert!(log_on(None));
        assert!(log_on(Some("1")));
        assert!(log_on(Some("")));
        assert!(!log_on(Some("0")));
        assert!(!log_on(Some(" off ")));
    }

    #[test]
    fn scale_parses_and_defaults_to_the_titles_count() {
        assert_eq!(parse_scale(None), Ok(1));
        for same in ["", " ", "0", "1"] {
            assert_eq!(parse_scale(Some(same)), Ok(1), "{same:?}");
        }
        assert_eq!(parse_scale(Some("2")), Ok(2));
        assert_eq!(parse_scale(Some(" 4 ")), Ok(4));
        assert_eq!(parse_scale(Some("1000")), Ok(MAX_SCALE));
        for bad in ["on", "-2", "2.5", "x"] {
            assert!(parse_scale(Some(bad)).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn the_scaled_count_is_capped_and_never_fewer() {
        assert_eq!(scaled(1, 4), 4);
        assert_eq!(scaled(64, 1), 64);
        assert_eq!(scaled(64, 4), 256);
        assert_eq!(scaled(2000, 4), MAX_COUNT);
        assert_eq!(scaled(u32::MAX, 4), u32::MAX);
        assert_eq!(scaled(5000, 2), 5000);
        // The title's own limits: the byte size in a u32, the index in 17 bits.
        assert!(u64::from(MAX_COUNT) * ELEMENT_BYTES <= u64::from(u32::MAX));
        assert!(MAX_COUNT < 0x1_FFFE);
    }

    #[test]
    fn memory_of_contexts() {
        assert!((mib(4) - 4.0 * 38496.0 / 1048576.0).abs() < 1e-9);
        assert!((mib(MAX_COUNT) - 150.375).abs() < 1e-9);
    }

    #[test]
    fn the_peak_is_kept_and_a_full_pool_is_said() {
        let mut p = Peak::default();
        p.sample(8, 3);
        p.sample(8, 8);
        p.sample(8, 2);
        assert_eq!(p, Peak { count: 8, now: 2, peak: 8, full: 1 });
        assert!(p.text().starts_with("job pool: 8 contexts, in use now 2, peak 8 since start"), "{}", p.text());
        assert!(p.text().contains("every context was taken in 1 samples"));
        let mut quiet = Peak::default();
        quiet.sample(8, 1);
        assert!(!quiet.text().contains("every context"));
    }

    #[test]
    fn the_pool_is_read_from_its_global() {
        let mut pool = [0u32; 8];
        pool[2] = 0x9660; // +0x8
        pool[3] = 64; // +0xC
        pool[4] = 17; // +0x10
        let object: usize = pool.as_mut_ptr() as usize;
        let none: usize = 0;
        assert_eq!(read_pool(&object as *const usize as usize), Some([0x9660, 64, 17]));
        assert_eq!(read_pool(&none as *const usize as usize), None);
    }
}
