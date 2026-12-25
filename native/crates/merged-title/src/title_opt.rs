//! Patches of the title's own code (build 1.0.2.1), each behind its own
//! switch and off by default. Port of larp-more-better v0.5.0
//! title-code patch module (REA lineage, GPL-3.0), checked against the
//! image and changed where the original was not exact:
//!
//! - `LARP_PSO_CACHE=1` (`verify`: every hit is checked against the
//!   title's own answer, which is the one returned): a per-thread cache in
//!   front of the title's pipeline lookup `sub_140B5A5D0`. The lookup hashes
//!   what its descriptor names (`0xb5a5e0..0xb5a7b5`) and finds the pipeline
//!   of that hash in a table under a lock all recording threads share
//!   (`0x1475d5b18`). The cache keys on every value that hash is made of, read
//!   from the same places, so a key gives the hash and the hash the
//!   pipeline: an entry of a table is set once (a new one, `0xb5abdd`; moved
//!   between the two tables with its pointer, `0xc9e750`) and dropped only
//!   when the tables are emptied (`sub_142482C70`, hooked: the cache's
//!   generation moves on before and after; or at exit). Change from the
//!   source: the two values the lookup reads from the table at
//!   `0x1475a4870` (by `desc[0x15] & 0x7f` and `desc[0x16]`, a table filled
//!   at run time) are keyed by value, not by their indices. A lookup that
//!   asks for a synchronous build, has its own vertex declaration, or finds
//!   the tables empty passes to the title's code.
//! - `LARP_CAS_TO_LOCK_ADD=1`: 44 loops that add `±0x4000000` to a word
//!   with `lock cmpxchg` until it takes (`[grcContext+0x12198]`, every draw
//!   and dispatch of a recording thread) become one `lock xadd` that leaves
//!   every register and flag as the loop left them (`eax` and `ecx` the old
//!   value, the loop's register the new one, flags of `cmp ecx, eax`). Change
//!   from the source: no site is cut down to a bare `lock add` on a liveness
//!   argument; each patch is built from the loop's own bytes and decoded
//!   back before it is written.
//! - `LARP_DIV4_PATCH=1`: in `sub_144D9F200` a constant size lookup
//!   (`sub_144D9F3C0(0x27)` = 32 bits, `>> 3` = 4) and a 64-bit `div` become
//!   `mov rax, r14; shr rax, 2`. Change from the source: the quotient is
//!   taken over all 64 bits (the source's `shr eax, 2` drops bits 32 and 33),
//!   so the stored low half is the `div`'s for every size.
//! - `LARP_FAST_SCAN_4DA9EC0=1`: `sub_144DA9EC0` (once per recording task
//!   and per frame) walks 2,248 words of a context, releasing each non-zero
//!   one in order and zeroing it; the walk tests 16 words at a time
//!   (AVX2) and releases the same words, in the same order.
//! - `LARP_STREAM_BIT_TEST_OR=1`: `sub_144D9EDF0`, which marks a streaming
//!   index resident with `lock or [rcx+rax*4], bit`, first tests the bit and
//!   leaves the locked write (and the cache line's move to this core) out
//!   when it is already set. From larp-more-better v0.7.0
//!   (`crates/larp-recomp/src/tupdate.rs`, its `ORIG96`/`PATCH96`).
//! - `LARP_PRERENDER_PREFETCH=1`: `sub_144EEA9A0`, the pre-render bucket's
//!   worker, which claims its 32-byte records one at a time, prefetches the
//!   record two on (`prefetcht0 [rax+0x40]`) in the space of a redundant
//!   `mov eax, eax`; the same record, registers and calls. From
//!   larp-more-better v0.6.3/v0.7.0 by way of tequila 7a93af497a
//!   (`crates/larp-recomp/src/tupdate.rs`, its `LARP_RECOMP_TUPDATE_OPT`).
//!
//! Each is written only on the image of build 1.0.2.1 (its hash), and only
//! if the code it changes is byte for byte as that build has it; one that
//! does not match is left out and said. A minute's line in the log counts
//! the cache's hits and the scan's calls.

use std::cell::{Cell, RefCell};
use std::sync::Mutex;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::time::Instant;

const RETAIL: &str = "b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93";

/// The title's image.
static BASE: AtomicUsize = AtomicUsize::new(0);

fn bytes(base: usize, rva: usize, n: usize) -> &'static [u8] {
    // SAFETY: inside the mapped image (checked code and read-only data).
    unsafe { std::slice::from_raw_parts((base + rva) as *const u8, n) }
}

/// FNV-1a, 64 bits.
fn fnv1a64(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h, &b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3))
}

/// Whether the code at `rva` (`len` bytes) hashes to `fnv`.
fn code_is(base: usize, (rva, len, fnv): (usize, usize, u64)) -> bool {
    fnv1a64(bytes(base, rva, len)) == fnv
}

// ---------------------------------------------------------------------------
// The minute's line.
// ---------------------------------------------------------------------------

static PSO_HITS: AtomicU64 = AtomicU64::new(0);
static PSO_MISSES: AtomicU64 = AtomicU64::new(0);
static PSO_PASSED: AtomicU64 = AtomicU64::new(0);
static PSO_MISMATCHES: AtomicU64 = AtomicU64::new(0);
static SCAN_CALLS: AtomicU64 = AtomicU64::new(0);
static SCAN_RELEASED: AtomicU64 = AtomicU64::new(0);

static STARTED: OnceLock<Instant> = OnceLock::new();
/// When the last line was written (milliseconds after [`STARTED`]).
static REPORTED_MS: AtomicU64 = AtomicU64::new(0);
/// The counts at the last line.
static REPORTED: Mutex<[u64; 6]> = Mutex::new([0; 6]);
const REPORT_EVERY_MS: u64 = 60_000;

/// `LARP_PSO_CACHE=verify` only: every five seconds (at the next hand-in of counts) the hits
/// checked against the title's own lookup and those that differed since the start, as
/// `TITLECPU_VERIFY checked=<n> differ=<n> patch=pso_cache`. The other patches have no verify mode.
fn verify_line() {
    static LAST_MS: AtomicU64 = AtomicU64::new(0);
    if !PSO_VERIFY.load(Ordering::Relaxed) {
        return;
    }
    let Some(started) = STARTED.get() else { return };
    let now = started.elapsed().as_millis() as u64;
    let last = LAST_MS.load(Ordering::Relaxed);
    if now < last + 5000 || LAST_MS.compare_exchange(last, now, Ordering::Relaxed, Ordering::Relaxed).is_err() {
        return;
    }
    tracing::info!(
        "TITLECPU_VERIFY checked={} differ={} patch=pso_cache",
        PSO_HITS.load(Ordering::Relaxed),
        PSO_MISMATCHES.load(Ordering::Relaxed)
    );
}

/// Writes the minute's line if a minute has passed since the last; called
/// when a thread hands its counts in (every few thousand events), so one
/// thread a minute takes the lock.
fn maybe_report() {
    let Some(started) = STARTED.get() else { return };
    let now = started.elapsed().as_millis() as u64;
    let last = REPORTED_MS.load(Ordering::Relaxed);
    if now < last + REPORT_EVERY_MS
        || REPORTED_MS.compare_exchange(last, now, Ordering::Relaxed, Ordering::Relaxed).is_err()
    {
        return;
    }
    let counts = [&PSO_HITS, &PSO_MISSES, &PSO_PASSED, &PSO_MISMATCHES, &SCAN_CALLS, &SCAN_RELEASED].map(|c| c.load(Ordering::Relaxed));
    let Ok(mut before) = REPORTED.lock() else { return };
    let d: [u64; 6] = std::array::from_fn(|i| counts[i].wrapping_sub(before[i]));
    *before = counts;
    drop(before);
    let looked = d[0] + d[1];
    tracing::info!(
        pso_hits = d[0],
        pso_misses = d[1],
        pso_passed = d[2],
        pso_mismatches = d[3],
        scan_calls = d[4],
        scan_released = d[5],
        "title code patches, last minute: pipeline cache {} of {} lookups hit ({} passed to the title, {} mismatches), sparse scan {} calls releasing {} pages",
        d[0],
        looked,
        d[2],
        d[3],
        d[4],
        d[5],
    );
}

// ---------------------------------------------------------------------------
// LARP_PSO_CACHE: the pipeline lookup.
// ---------------------------------------------------------------------------

const PSO_LOOKUP: usize = 0x00b5_a5d0;
const PSO_LOOKUP_ENTRY: [u8; 6] = [0x41, 0x57, 0x41, 0x56, 0x41, 0x55];
/// The lookup's hashing of its descriptor, and its own-declaration path.
const PSO_KEY_CODE: (usize, usize, u64) = (0x00b5_a5d0, 0x1e5, 0x7b92_e65f_0f1a_68bc);
const PSO_CUSTOM_CODE: (usize, usize, u64) = (0x00b5_acf5, 0x26, 0xeb66_03f4_fcbe_2416);
/// The tables' emptying (`void(void)`, one caller at `0x248b697`).
const PSO_TEARDOWN: usize = 0x0248_2c70;
const PSO_TEARDOWN_ENTRY: [u8; 6] = [0x41, 0x56, 0x56, 0x57, 0x55, 0x53];
const PSO_TEARDOWN_CODE: (usize, usize, u64) = (0x0248_2c70, 0x0a, 0xb414_2192_7d42_d5f4);

/// The lookup's first table: its capacity (`u32`) and entries.
const PSO_TABLE_CAP: usize = 0x075d_5ad8;
const PSO_TABLE_PTR: usize = 0x075d_5ae0;
/// The state tables the descriptor indexes (each entry's hash at `+8`).
const BLEND_TABLE: usize = 0x075a_7ee0;
const DS_TABLE: usize = 0x075a_58d0;
const RS_TABLE: usize = 0x075a_5080;
/// The depth state used when the descriptor names no depth format.
const DS_FALLBACK: usize = 0x09dd_6f40;
/// The table read by `desc[0x16]` and `desc[0x15] & 0x7f` (`0xb5a67c`).
const FORMAT_TABLE: usize = 0x075a_4870;
/// Index bounds kept from the source (a larger index passes to the title).
const BLEND_SLOTS: usize = 512;
const DS_SLOTS: usize = 270;
const RS_SLOTS: usize = 78;

const PSO_SETS: usize = 128;
const PSO_GEN_MASK: u64 = (1 << 40) - 1;
/// A thread hands its counts in after this many lookups.
const PSO_FLUSH_EVERY: u32 = 4096;

static ORIG_PSO_LOOKUP: AtomicUsize = AtomicUsize::new(0);
static ORIG_PSO_TEARDOWN: AtomicUsize = AtomicUsize::new(0);
/// The cache's generation (never 0): entries of another are not found.
static PSO_GEN: AtomicU64 = AtomicU64::new(1);
/// Whether the first table was seen holding entries (so its emptying by
/// other code moves the generation on too).
static PSO_TABLE_SEEN: AtomicBool = AtomicBool::new(false);
static PSO_VERIFY: AtomicBool = AtomicBool::new(false);

fn bump_pso_gen() {
    let _ = PSO_GEN.fetch_update(Ordering::AcqRel, Ordering::Acquire, |g| {
        let next = g.wrapping_add(1) & PSO_GEN_MASK;
        Some(if next == 0 { 1 } else { next })
    });
}

fn pso_gen() -> u64 {
    PSO_GEN.load(Ordering::Acquire)
}

/// What the lookup hashes, read as it reads it.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
struct PsoKey {
    /// `*(u64*)(prog + 0x68)`.
    prog: u64,
    /// `*(u64*)(BLEND[desc.u16[0x10]] + 8)`.
    blend: u64,
    /// `*(u64*)(DS[desc[0x1f] ? desc.u16[0x12] : fallback] + 8)`.
    ds: u64,
    /// `*(u64*)(RS[desc[0x14]] + 8)`.
    rs: u64,
    /// `desc[0x18..0x20]` (with `desc[0x17]` in `low`, the nine bytes hashed).
    tail: u64,
    /// `FORMAT[desc[0x16]]`.
    format_a: u64,
    /// `FORMAT[desc[0x15] & 0x7f]`.
    format_b: u64,
    /// `desc[0x17] | generation << 8` (never 0 for a key).
    low: u64,
}

impl PsoKey {
    fn set(&self) -> usize {
        let mut h = self.prog
            ^ self.blend.wrapping_mul(0x9e37_79b9_7f4a_7c15)
            ^ self.ds.wrapping_mul(0xbf58_476d_1ce4_e5b9)
            ^ self.rs.wrapping_mul(0x94d0_49bb_1331_11eb)
            ^ self.tail.wrapping_mul(0x517c_c1b7_2722_0a95)
            ^ self.format_a.wrapping_mul(0x2545_f491_4f6c_dd1d)
            ^ self.format_b.rotate_left(29)
            ^ (self.low & 0xff).wrapping_mul(0xd6e8_feb8_6659_fd93);
        h ^= h >> 32;
        h ^= h >> 16;
        (h as usize) & (PSO_SETS - 1)
    }
}

#[derive(Clone, Copy, Default)]
struct PsoEntry {
    key: PsoKey,
    pso: usize,
}

/// A thread's cache: 128 sets of two (20 KiB), and its counts not yet
/// handed in.
struct PsoCache {
    sets: [[PsoEntry; 2]; PSO_SETS],
    /// The way of each set to replace next.
    next: [u8; PSO_SETS],
    hits: u32,
    misses: u32,
    passed: u32,
}

impl PsoCache {
    fn new() -> Self {
        Self { sets: [[PsoEntry::default(); 2]; PSO_SETS], next: [0; PSO_SETS], hits: 0, misses: 0, passed: 0 }
    }

    fn find(&mut self, key: &PsoKey) -> usize {
        let s = key.set();
        for way in 0..2 {
            if self.sets[s][way].key == *key {
                self.next[s] = (way ^ 1) as u8;
                return self.sets[s][way].pso;
            }
        }
        0
    }

    fn put(&mut self, key: &PsoKey, pso: usize) {
        let s = key.set();
        let way = (0..2).find(|&w| self.sets[s][w].key == *key).unwrap_or(usize::from(self.next[s] & 1));
        self.sets[s][way] = PsoEntry { key: *key, pso };
        self.next[s] = (way ^ 1) as u8;
    }

    /// Counts one lookup; hands the counts in now and then.
    fn count(&mut self, hit: bool, passed: bool) {
        if passed {
            self.passed += 1;
        } else if hit {
            self.hits += 1;
        } else {
            self.misses += 1;
        }
        if self.hits + self.misses + self.passed >= PSO_FLUSH_EVERY {
            PSO_HITS.fetch_add(u64::from(self.hits), Ordering::Relaxed);
            PSO_MISSES.fetch_add(u64::from(self.misses), Ordering::Relaxed);
            PSO_PASSED.fetch_add(u64::from(self.passed), Ordering::Relaxed);
            (self.hits, self.misses, self.passed) = (0, 0, 0);
            maybe_report();
            verify_line();
        }
    }
}

thread_local! {
    /// The thread's cache, on the heap (20 KiB off the title thread's stack);
    /// a lookup that finds it borrowed passes to the title.
    static PSO_CACHE: RefCell<Option<Box<PsoCache>>> = const { RefCell::new(None) };
}

fn with_cache<R>(f: impl FnOnce(&mut PsoCache) -> R) -> Option<R> {
    PSO_CACHE
        .try_with(|cell| {
            let mut guard = cell.try_borrow_mut().ok()?;
            Some(f(guard.get_or_insert_with(|| Box::new(PsoCache::new()))))
        })
        .ok()
        .flatten()
}

/// Where the lookup reads what it hashes.
#[derive(Clone, Copy)]
struct PsoTables {
    cap: usize,
    ptr: usize,
    blend: usize,
    ds: usize,
    rs: usize,
    ds_fallback: usize,
    format: usize,
}

impl PsoTables {
    fn at(base: usize) -> Self {
        Self {
            cap: base + PSO_TABLE_CAP,
            ptr: base + PSO_TABLE_PTR,
            blend: base + BLEND_TABLE,
            ds: base + DS_TABLE,
            rs: base + RS_TABLE,
            ds_fallback: base + DS_FALLBACK,
            format: base + FORMAT_TABLE,
        }
    }

    /// Whether the first table holds entries.
    ///
    /// # Safety
    /// The addresses are the title's (or a test's) live words.
    unsafe fn live(&self) -> bool {
        // SAFETY: the caller's promise.
        unsafe { (self.cap as *const u32).read_volatile() != 0 && (self.ptr as *const usize).read_volatile() != 0 }
    }

    /// The key of `desc` as the lookup reads it (`0xb5a5e0..0xb5a694`),
    /// `None` where the lookup would take its own-declaration path
    /// (`0xb5acf5`), a pointer is null, or an index is beyond the source's
    /// bounds.
    ///
    /// # Safety
    /// `desc` is a descriptor the title passes to its lookup, and the tables
    /// are live.
    unsafe fn key(&self, desc: *const u8, generation: u64) -> Option<PsoKey> {
        if desc.is_null() {
            return None;
        }
        // SAFETY: the descriptor's words and the tables', read as the
        // lookup reads them (the same addresses, bounded indices).
        unsafe {
            let prog = (desc as *const *const u8).read();
            if prog.is_null() {
                return None;
            }
            // `0xb5a5fc`: with `desc+8` set, the fast path only if
            // `prog+8` is null or has bit 4 of its byte `0x56`.
            if !(desc.add(8) as *const *const u8).read().is_null() {
                let decl = (prog.add(8) as *const *const u8).read();
                if !decl.is_null() && *decl.add(0x56) & 0x10 == 0 {
                    return None;
                }
            }
            let blend_slot = usize::from((desc.add(0x10) as *const u16).read_unaligned());
            let tail = (desc.add(0x18) as *const u64).read_unaligned();
            let ds_slot = if (tail >> 56) as u8 == 0 {
                usize::from((self.ds_fallback as *const u16).read_volatile())
            } else {
                usize::from((desc.add(0x12) as *const u16).read_unaligned())
            };
            let rs_slot = usize::from(*desc.add(0x14));
            if blend_slot >= BLEND_SLOTS || ds_slot >= DS_SLOTS || rs_slot >= RS_SLOTS {
                return None;
            }
            let blend = (self.blend as *const *const u8).add(blend_slot).read_volatile();
            let ds = (self.ds as *const *const u8).add(ds_slot).read_volatile();
            let rs = (self.rs as *const *const u8).add(rs_slot).read_volatile();
            if blend.is_null() || ds.is_null() || rs.is_null() {
                return None;
            }
            let format = self.format as *const u64;
            Some(PsoKey {
                prog: (prog.add(0x68) as *const u64).read(),
                blend: (blend.add(8) as *const u64).read(),
                ds: (ds.add(8) as *const u64).read(),
                rs: (rs.add(8) as *const u64).read(),
                tail,
                format_a: format.add(usize::from(*desc.add(0x16))).read_volatile(),
                format_b: format.add(usize::from(*desc.add(0x15) & 0x7f)).read_volatile(),
                low: u64::from(*desc.add(0x17)) | generation << 8,
            })
        }
    }
}

/// The lookup through the cache; `title` is the lookup as it was.
///
/// # Safety
/// As [`PsoTables::key`]; `title` is the lookup.
unsafe fn pso_lookup(tables: &PsoTables, desc: *const u8, sync: u8, title: impl Fn(*const u8, u8) -> usize) -> usize {
    // SAFETY: the caller's promise.
    if !unsafe { tables.live() } {
        if PSO_TABLE_SEEN.swap(false, Ordering::AcqRel) {
            bump_pso_gen();
        }
        with_cache(|c| c.count(false, true));
        return title(desc, sync);
    }
    // A synchronous build is the title's to do (and never cached).
    if sync != 0 {
        with_cache(|c| c.count(false, true));
        return title(desc, sync);
    }
    if !PSO_TABLE_SEEN.load(Ordering::Relaxed) {
        PSO_TABLE_SEEN.store(true, Ordering::Relaxed);
    }
    let generation = pso_gen();
    // SAFETY: the caller's promise.
    let Some(key) = (unsafe { tables.key(desc, generation) }) else {
        with_cache(|c| c.count(false, true));
        return title(desc, sync);
    };
    let hit = with_cache(|c| c.find(&key)).unwrap_or(0);
    // The generation read again: tables emptied since are not trusted.
    if hit != 0 && pso_gen() == generation {
        if PSO_VERIFY.load(Ordering::Relaxed) {
            let own = title(desc, sync);
            if own != hit {
                let n = PSO_MISMATCHES.fetch_add(1, Ordering::Relaxed) + 1;
                if n <= 16 {
                    tracing::warn!(
                        cached = format_args!("{hit:#x}"),
                        title = format_args!("{own:#x}"),
                        "LARP_PSO_CACHE=verify: the cache's pipeline is not the title's ({n} so far)"
                    );
                }
            }
            with_cache(|c| c.count(true, false));
            return own;
        }
        with_cache(|c| c.count(true, false));
        return hit;
    }
    let pso = title(desc, sync);
    // Kept only if nothing it was keyed by moved during the title's lookup.
    // SAFETY: the caller's promise.
    if pso != 0
        && unsafe { tables.live() }
        && pso_gen() == generation
        && unsafe { tables.key(desc, generation) } == Some(key)
    {
        with_cache(|c| {
            c.put(&key, pso);
            c.count(false, false);
        });
    } else {
        with_cache(|c| c.count(false, false));
    }
    pso
}

/// In place of the lookup `sub_140B5A5D0(desc, sync)`.
extern "system" fn pso_lookup_hook(desc: usize, sync: usize, c: usize, d: usize) -> usize {
    // SAFETY: the lookup as it was (the detour's copy).
    let title: extern "system" fn(usize, usize, usize, usize) -> usize =
        unsafe { std::mem::transmute(ORIG_PSO_LOOKUP.load(Ordering::Acquire)) };
    let tables = PsoTables::at(BASE.load(Ordering::Relaxed));
    // SAFETY: the title's descriptor and tables, on a title thread.
    unsafe { pso_lookup(&tables, desc as *const u8, sync as u8, |desc, _| title(desc as usize, sync, c, d)) }
}

/// In place of the tables' emptying `sub_142482C70`.
extern "system" fn pso_teardown_hook(a: usize, b: usize, c: usize, d: usize) -> usize {
    bump_pso_gen();
    PSO_TABLE_SEEN.store(false, Ordering::Release);
    // SAFETY: the function as it was.
    let title: extern "system" fn(usize, usize, usize, usize) -> usize =
        unsafe { std::mem::transmute(ORIG_PSO_TEARDOWN.load(Ordering::Acquire)) };
    let result = title(a, b, c, d);
    bump_pso_gen();
    result
}

fn install_pso_cache(base: usize, verify: bool) {
    let code_ok = code_is(base, PSO_KEY_CODE) && code_is(base, PSO_CUSTOM_CODE) && code_is(base, PSO_TEARDOWN_CODE);
    if !code_ok {
        tracing::warn!("LARP_PSO_CACHE: the pipeline lookup differs from build 1.0.2.1; not cached");
        return;
    }
    PSO_VERIFY.store(verify, Ordering::Relaxed);
    // SAFETY: the image of this build (hash and code checked), mapped at
    // `base`; the entries are whole instructions no branch enters; no title
    // code runs yet.
    if let Err(e) = unsafe {
        crate::loader::detour(base + PSO_TEARDOWN, &PSO_TEARDOWN_ENTRY, &[], pso_teardown_hook as *const () as usize, &ORIG_PSO_TEARDOWN)
    } {
        tracing::warn!("LARP_PSO_CACHE: the tables' emptying not hooked ({e}); not cached");
        return;
    }
    // SAFETY: as above.
    match unsafe { crate::loader::detour(base + PSO_LOOKUP, &PSO_LOOKUP_ENTRY, &[], pso_lookup_hook as *const () as usize, &ORIG_PSO_LOOKUP) } {
        Ok(()) => tracing::info!(
            verify,
            "LARP_PSO_CACHE: the pipeline lookup (0x140b5a5d0) goes through a per-thread cache of {} entries{}",
            PSO_SETS * 2,
            if verify { ", every hit checked against the title's own lookup" } else { "" }
        ),
        // The emptying's hook stays: it only moves the generation on.
        Err(e) => tracing::warn!("LARP_PSO_CACHE: the pipeline lookup not hooked ({e}); not cached"),
    }
}

// ---------------------------------------------------------------------------
// LARP_CAS_TO_LOCK_ADD: compare-exchange add loops to one `lock xadd`.
// ---------------------------------------------------------------------------

/// A loop and what is before it in the span written: where the span
/// begins and its bytes as the build has them.
struct CasSite {
    at: usize,
    old: &'static [u8],
}

/// The 44 loops (span starts from the source's table; `0x325b220` begins
/// nine bytes before the source's span, at the loop's load, so the patch
/// keeps the flags of the loop's `cmp`).
static CAS_SITES: [CasSite; 44] = [
    CasSite { at: 0x0005_6ab7, old: &[0x8B, 0x4D, 0x00, 0x8D, 0x91, 0x00, 0x00, 0x00, 0x04, 0x89, 0xC8, 0xF0, 0x0F, 0xB1, 0x55, 0x00, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xED] },
    CasSite { at: 0x0005_6add, old: &[0x8B, 0x4D, 0x00, 0x8D, 0x91, 0x00, 0x00, 0x00, 0xFC, 0x89, 0xC8, 0xF0, 0x0F, 0xB1, 0x55, 0x00, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xED] },
    CasSite { at: 0x0009_3321, old: &[0x8B, 0x0E, 0x8D, 0x91, 0x00, 0x00, 0x00, 0x04, 0x89, 0xC8, 0xF0, 0x0F, 0xB1, 0x16, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xEE] },
    CasSite { at: 0x0009_43c4, old: &[0x41, 0x8B, 0x0F, 0x44, 0x8D, 0x81, 0x00, 0x00, 0x00, 0x04, 0x89, 0xC8, 0xF0, 0x45, 0x0F, 0xB1, 0x07, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xEC] },
    CasSite { at: 0x0009_43e8, old: &[0x41, 0x8B, 0x0F, 0x8D, 0x91, 0x00, 0x00, 0x00, 0xFC, 0x89, 0xC8, 0xF0, 0x41, 0x0F, 0xB1, 0x17, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xED] },
    CasSite { at: 0x000b_fb40, old: &[0x8B, 0x0B, 0x8D, 0x91, 0x00, 0x00, 0x00, 0x04, 0x89, 0xC8, 0xF0, 0x0F, 0xB1, 0x13, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xEE] },
    CasSite { at: 0x000b_fb64, old: &[0x8B, 0x0B, 0x8D, 0x91, 0x00, 0x00, 0x00, 0xFC, 0x89, 0xC8, 0xF0, 0x0F, 0xB1, 0x13, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xEE] },
    CasSite { at: 0x000b_fc3d, old: &[0x8B, 0x0B, 0x8D, 0x91, 0x00, 0x00, 0x00, 0x04, 0x89, 0xC8, 0xF0, 0x0F, 0xB1, 0x13, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xEE] },
    CasSite { at: 0x000b_fc61, old: &[0x8B, 0x0B, 0x8D, 0x91, 0x00, 0x00, 0x00, 0xFC, 0x89, 0xC8, 0xF0, 0x0F, 0xB1, 0x13, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xEE] },
    CasSite { at: 0x000b_fd14, old: &[0x8B, 0x0B, 0x8D, 0x91, 0x00, 0x00, 0x00, 0x04, 0x89, 0xC8, 0xF0, 0x0F, 0xB1, 0x13, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xEE] },
    CasSite { at: 0x000b_fd38, old: &[0x8B, 0x0B, 0x8D, 0x91, 0x00, 0x00, 0x00, 0xFC, 0x89, 0xC8, 0xF0, 0x0F, 0xB1, 0x13, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xEE] },
    CasSite { at: 0x0013_9b59, old: &[0x8B, 0x0F, 0x8D, 0x91, 0x00, 0x00, 0x00, 0xFC, 0x89, 0xC8, 0xF0, 0x0F, 0xB1, 0x17, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xEE] },
    CasSite { at: 0x0013_e39d, old: &[0x41, 0x8B, 0x0C, 0x24, 0x44, 0x8D, 0x81, 0x00, 0x00, 0x00, 0x04, 0x89, 0xC8, 0xF0, 0x45, 0x0F, 0xB1, 0x04, 0x24, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xEB] },
    CasSite { at: 0x0013_e3c3, old: &[0x41, 0x8B, 0x0C, 0x24, 0x8D, 0x91, 0x00, 0x00, 0x00, 0xFC, 0x89, 0xC8, 0xF0, 0x41, 0x0F, 0xB1, 0x14, 0x24, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xEC] },
    CasSite { at: 0x0014_06ae, old: &[0x8B, 0x0F, 0x8D, 0x91, 0x00, 0x00, 0x00, 0xFC, 0x89, 0xC8, 0xF0, 0x0F, 0xB1, 0x17, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xEE] },
    CasSite { at: 0x0027_47e2, old: &[0x8B, 0x4D, 0x00, 0x8D, 0x91, 0x00, 0x00, 0x00, 0x04, 0x89, 0xC8, 0xF0, 0x0F, 0xB1, 0x55, 0x00, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xED] },
    CasSite { at: 0x0027_4808, old: &[0x8B, 0x4D, 0x00, 0x8D, 0x91, 0x00, 0x00, 0x00, 0xFC, 0x89, 0xC8, 0xF0, 0x0F, 0xB1, 0x55, 0x00, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xED] },
    CasSite { at: 0x0248_cb24, old: &[0x41, 0x8B, 0x4D, 0x00, 0x8D, 0x91, 0x00, 0x00, 0x00, 0x04, 0x89, 0xC8, 0xF0, 0x41, 0x0F, 0xB1, 0x55, 0x00, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xEC] },
    CasSite { at: 0x0248_cb4c, old: &[0x41, 0x8B, 0x4D, 0x00, 0x8D, 0x91, 0x00, 0x00, 0x00, 0xFC, 0x89, 0xC8, 0xF0, 0x41, 0x0F, 0xB1, 0x55, 0x00, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xEC] },
    CasSite { at: 0x0248_cc74, old: &[0x41, 0x8B, 0x4D, 0x00, 0x8D, 0x91, 0x00, 0x00, 0x00, 0x04, 0x89, 0xC8, 0xF0, 0x41, 0x0F, 0xB1, 0x55, 0x00, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xEC] },
    CasSite { at: 0x0248_cc9c, old: &[0x41, 0x8B, 0x4D, 0x00, 0x8D, 0x91, 0x00, 0x00, 0x00, 0xFC, 0x89, 0xC8, 0xF0, 0x41, 0x0F, 0xB1, 0x55, 0x00, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xEC] },
    CasSite { at: 0x0248_cd74, old: &[0x41, 0x8B, 0x0E, 0x44, 0x8D, 0x81, 0x00, 0x00, 0x00, 0x04, 0x89, 0xC8, 0xF0, 0x45, 0x0F, 0xB1, 0x06, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xEC] },
    CasSite { at: 0x0248_cd98, old: &[0x41, 0x8B, 0x0E, 0x8D, 0x91, 0x00, 0x00, 0x00, 0xFC, 0x89, 0xC8, 0xF0, 0x41, 0x0F, 0xB1, 0x16, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xED] },
    CasSite { at: 0x0248_ce92, old: &[0x8B, 0x4D, 0x00, 0x8D, 0x91, 0x00, 0x00, 0x00, 0x04, 0x89, 0xC8, 0xF0, 0x0F, 0xB1, 0x55, 0x00, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xED] },
    CasSite { at: 0x0248_ceb8, old: &[0x8B, 0x4D, 0x00, 0x8D, 0x91, 0x00, 0x00, 0x00, 0xFC, 0x89, 0xC8, 0xF0, 0x0F, 0xB1, 0x55, 0x00, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xED] },
    CasSite { at: 0x0248_d08f, old: &[0x41, 0x8B, 0x4D, 0x00, 0x8D, 0x91, 0x00, 0x00, 0x00, 0x04, 0x89, 0xC8, 0xF0, 0x41, 0x0F, 0xB1, 0x55, 0x00, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xEC] },
    CasSite { at: 0x0248_d0b7, old: &[0x41, 0x8B, 0x4D, 0x00, 0x8D, 0x91, 0x00, 0x00, 0x00, 0xFC, 0x89, 0xC8, 0xF0, 0x41, 0x0F, 0xB1, 0x55, 0x00, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xEC] },
    CasSite { at: 0x0248_d238, old: &[0x41, 0x8B, 0x0C, 0x24, 0x8D, 0x91, 0x00, 0x00, 0x00, 0x04, 0x89, 0xC8, 0xF0, 0x41, 0x0F, 0xB1, 0x14, 0x24, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xEC] },
    CasSite { at: 0x0248_d260, old: &[0x41, 0x8B, 0x0C, 0x24, 0x8D, 0x91, 0x00, 0x00, 0x00, 0xFC, 0x89, 0xC8, 0xF0, 0x41, 0x0F, 0xB1, 0x14, 0x24, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xEC] },
    CasSite { at: 0x0248_d3df, old: &[0x41, 0x8B, 0x4D, 0x00, 0x8D, 0x91, 0x00, 0x00, 0x00, 0x04, 0x89, 0xC8, 0xF0, 0x41, 0x0F, 0xB1, 0x55, 0x00, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xEC] },
    CasSite { at: 0x0248_d407, old: &[0x41, 0x8B, 0x4D, 0x00, 0x8D, 0x91, 0x00, 0x00, 0x00, 0xFC, 0x89, 0xC8, 0xF0, 0x41, 0x0F, 0xB1, 0x55, 0x00, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xEC] },
    CasSite { at: 0x0248_d588, old: &[0x41, 0x8B, 0x0C, 0x24, 0x8D, 0x91, 0x00, 0x00, 0x00, 0x04, 0x89, 0xC8, 0xF0, 0x41, 0x0F, 0xB1, 0x14, 0x24, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xEC] },
    CasSite { at: 0x0248_d5b0, old: &[0x41, 0x8B, 0x0C, 0x24, 0x8D, 0x91, 0x00, 0x00, 0x00, 0xFC, 0x89, 0xC8, 0xF0, 0x41, 0x0F, 0xB1, 0x14, 0x24, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xEC] },
    CasSite { at: 0x0249_0e44, old: &[0x8B, 0x0E, 0x8D, 0x91, 0x00, 0x00, 0x00, 0xFC, 0x89, 0xC8, 0xF0, 0x0F, 0xB1, 0x16, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xEE] },
    CasSite { at: 0x0249_0e9d, old: &[0x8B, 0x0E, 0x8D, 0x91, 0x00, 0x00, 0x00, 0x04, 0x89, 0xC8, 0xF0, 0x0F, 0xB1, 0x16, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xEE] },
    CasSite { at: 0x0249_21c7, old: &[0x8B, 0x0E, 0x8D, 0x91, 0x00, 0x00, 0x00, 0x04, 0x89, 0xC8, 0xF0, 0x0F, 0xB1, 0x16, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xEE] },
    CasSite { at: 0x0249_21dd, old: &[0x8B, 0x0E, 0x8D, 0x91, 0x00, 0x00, 0x00, 0xFC, 0x89, 0xC8, 0xF0, 0x0F, 0xB1, 0x16, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xEE] },
    CasSite { at: 0x0325_b220, old: &[0x8B, 0x0E, 0x48, 0x8D, 0xBB, 0xA8, 0x12, 0x00, 0x00, 0x8D, 0x91, 0x00, 0x00, 0x00, 0x04, 0x89, 0xC8, 0xF0, 0x0F, 0xB1, 0x16, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xEE] },
    CasSite { at: 0x04e3_3e94, old: &[0x41, 0x8B, 0x4D, 0x00, 0x0F, 0x1F, 0x84, 0x00, 0x00, 0x00, 0x00, 0x00, 0x8D, 0x91, 0x00, 0x00, 0x00, 0x04, 0x89, 0xC8, 0xF0, 0x41, 0x0F, 0xB1, 0x55, 0x00, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xEC] },
    CasSite { at: 0x04e3_3ec4, old: &[0x41, 0x8B, 0x4D, 0x00, 0x0F, 0x1F, 0x84, 0x00, 0x00, 0x00, 0x00, 0x00, 0x8D, 0x91, 0x00, 0x00, 0x00, 0xFC, 0x89, 0xC8, 0xF0, 0x41, 0x0F, 0xB1, 0x55, 0x00, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xEC] },
    CasSite { at: 0x0555_e6a4, old: &[0x66, 0x66, 0x66, 0x2E, 0x0F, 0x1F, 0x84, 0x00, 0x00, 0x00, 0x00, 0x00, 0x8D, 0x91, 0x00, 0x00, 0x00, 0x04, 0x89, 0xC8, 0xF0, 0x41, 0x0F, 0xB1, 0x16, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xED] },
    CasSite { at: 0x0555_e6d3, old: &[0x41, 0x8B, 0x0E, 0x66, 0x2E, 0x0F, 0x1F, 0x84, 0x00, 0x00, 0x00, 0x00, 0x00, 0x8D, 0x91, 0x00, 0x00, 0x00, 0xFC, 0x89, 0xC8, 0xF0, 0x41, 0x0F, 0xB1, 0x16, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xED] },
    CasSite { at: 0x0555_e881, old: &[0x66, 0x66, 0x66, 0x66, 0x66, 0x66, 0x2E, 0x0F, 0x1F, 0x84, 0x00, 0x00, 0x00, 0x00, 0x00, 0x8D, 0x91, 0x00, 0x00, 0x00, 0x04, 0x89, 0xC8, 0xF0, 0x41, 0x0F, 0xB1, 0x14, 0x24, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xEC] },
    CasSite { at: 0x0555_e8b4, old: &[0x41, 0x8B, 0x0C, 0x24, 0x0F, 0x1F, 0x84, 0x00, 0x00, 0x00, 0x00, 0x00, 0x8D, 0x91, 0x00, 0x00, 0x00, 0xFC, 0x89, 0xC8, 0xF0, 0x41, 0x0F, 0xB1, 0x14, 0x24, 0x39, 0xC1, 0x89, 0xC1, 0x75, 0xEC] },
];

/// Multi-byte no-ops (1 to 9 bytes).
const NOPS: [&[u8]; 9] = [
    &[0x90],
    &[0x66, 0x90],
    &[0x0F, 0x1F, 0x00],
    &[0x0F, 0x1F, 0x40, 0x00],
    &[0x0F, 0x1F, 0x44, 0x00, 0x00],
    &[0x66, 0x0F, 0x1F, 0x44, 0x00, 0x00],
    &[0x0F, 0x1F, 0x80, 0x00, 0x00, 0x00, 0x00],
    &[0x0F, 0x1F, 0x84, 0x00, 0x00, 0x00, 0x00, 0x00],
    &[0x66, 0x0F, 0x1F, 0x84, 0x00, 0x00, 0x00, 0x00, 0x00],
];

fn fill_nops(out: &mut Vec<u8>, len: usize) {
    while out.len() < len {
        let n = (len - out.len()).min(NOPS.len());
        out.extend_from_slice(NOPS[n - 1]);
    }
}

/// Whether two instructions address the same memory the same way.
fn same_memory(a: &iced_x86::Instruction, b: &iced_x86::Instruction) -> bool {
    a.memory_base() == b.memory_base()
        && a.memory_index() == b.memory_index()
        && a.memory_index_scale() == b.memory_index_scale()
        && a.memory_displacement64() == b.memory_displacement64()
        && a.segment_prefix() == b.segment_prefix()
}

/// The bytes that do what the span `old` (at `ip`) does, without its loop:
///
/// ```text
/// [nop | mov ecx, [M] | lea r64, [..]]*     ; before the loop
/// L: lea rN, [rcx + delta]
///    mov eax, ecx
///    lock cmpxchg [M], rN
///    cmp ecx, eax
///    mov ecx, eax
///    jne L
/// ```
///
/// becomes the kept `lea`s, then `mov eax, delta; lock xadd [M], eax;
/// mov ecx, eax; lea rN, [rcx + delta]; cmp ecx, eax` and no-ops. Once the
/// loop ends, `[M]` holds the old value plus `delta` (one atomic step, a full
/// barrier either way), `eax` and `ecx` the old value, `rN` the new one,
/// and the flags are those of a `cmp` of equals: so do they after the patch.
/// The loop's load `mov ecx, [M]` is dead after it (`ecx` is written from
/// the `xadd`). `None` for any other shape, or if the patch does not fit.
fn xadd_patch(ip: u64, old: &[u8]) -> Option<Vec<u8>> {
    use iced_x86::{Decoder, DecoderOptions, Instruction, Mnemonic, OpKind, Register};
    let mut decoder = Decoder::with_ip(64, old, ip, DecoderOptions::NONE);
    let mut found: Vec<(Instruction, usize)> = Vec::new();
    while decoder.can_decode() {
        let at = decoder.position();
        let ins = decoder.decode();
        if ins.is_invalid() {
            return None;
        }
        found.push((ins, at));
    }
    let n = found.len();
    if n < 6 {
        return None;
    }
    let (lea, lea_at) = found[n - 6];
    let (mov_eax, _) = found[n - 5];
    let (cas, cas_at) = found[n - 4];
    let (cmp, _) = found[n - 3];
    let (mov_ecx, _) = found[n - 2];
    let (jne, _) = found[n - 1];
    let reg = lea.op0_register();
    let delta = lea.memory_displacement64() as i64;
    let full = reg.full_register();
    let loop_ok = lea.mnemonic() == Mnemonic::Lea
        && reg.is_gpr32()
        && reg != Register::EAX
        && reg != Register::ECX
        && lea.memory_base() == Register::RCX
        && lea.memory_index() == Register::None
        && i32::try_from(delta).is_ok()
        && mov_eax.mnemonic() == Mnemonic::Mov
        && mov_eax.op0_register() == Register::EAX
        && mov_eax.op1_register() == Register::ECX
        && cas.mnemonic() == Mnemonic::Cmpxchg
        && cas.has_lock_prefix()
        && cas.op0_kind() == OpKind::Memory
        && cas.op1_register() == reg
        && cas.segment_prefix() == Register::None
        && !cas.is_ip_rel_memory_operand()
        && ![Register::RAX, Register::RCX, full].contains(&cas.memory_base())
        && ![Register::RAX, Register::RCX, full].contains(&cas.memory_index())
        && cmp.mnemonic() == Mnemonic::Cmp
        && cmp.op0_register() == Register::ECX
        && cmp.op1_register() == Register::EAX
        && mov_ecx.mnemonic() == Mnemonic::Mov
        && mov_ecx.op0_register() == Register::ECX
        && mov_ecx.op1_register() == Register::EAX
        && jne.mnemonic() == Mnemonic::Jne
        && jne.near_branch_target() == lea.ip();
    if !loop_ok {
        return None;
    }
    let mut out = Vec::with_capacity(old.len());
    // Before the loop: no-ops and its load go, a `lea` that touches none of
    // the loop's registers stays (in the same order before it).
    let untouched = |r: Register| r == Register::None || ![Register::RAX, Register::RCX, full, cas.memory_base(), cas.memory_index()].contains(&r.full_register());
    for &(ins, at) in &found[..n - 6] {
        match ins.mnemonic() {
            Mnemonic::Nop => {}
            Mnemonic::Mov if ins.op0_register() == Register::ECX && ins.op1_kind() == OpKind::Memory && same_memory(&ins, &cas) => {}
            Mnemonic::Lea
                if !ins.is_ip_rel_memory_operand()
                    && ins.op0_register().is_gpr64()
                    && untouched(ins.op0_register())
                    && untouched(ins.memory_base())
                    && untouched(ins.memory_index()) =>
            {
                out.extend_from_slice(&old[at..at + ins.len()]);
            }
            _ => return None,
        }
    }
    // `lock cmpxchg [M], rN` (F0 [REX] 0F B1 modrm ..) -> `lock xadd [M], eax`
    // (F0 [REX without R] 0F C1 modrm-with-reg-0 ..): the same memory operand.
    let cas_bytes = &old[cas_at..cas_at + cas.len()];
    let rex = usize::from((0x40..=0x4F).contains(&cas_bytes[1]));
    if cas_bytes[0] != 0xF0 || cas_bytes[1 + rex] != 0x0F || cas_bytes[2 + rex] != 0xB1 {
        return None;
    }
    out.push(0xB8);
    out.extend_from_slice(&(delta as i32).to_le_bytes());
    out.push(0xF0);
    if rex == 1 {
        out.push(cas_bytes[1] & !0x04);
    }
    out.extend_from_slice(&[0x0F, 0xC1, cas_bytes[3 + rex] & !0x38]);
    out.extend_from_slice(&cas_bytes[4 + rex..]);
    out.extend_from_slice(&[0x89, 0xC1]);
    out.extend_from_slice(&old[lea_at..lea_at + lea.len()]);
    out.extend_from_slice(&[0x39, 0xC1]);
    if out.len() > old.len() {
        return None;
    }
    fill_nops(&mut out, old.len());
    // Decoded back: the kept, the five, then only no-ops, to the span's end.
    let mut back = Decoder::with_ip(64, &out, ip, DecoderOptions::NONE);
    let mut got = Vec::new();
    while back.can_decode() {
        let ins = back.decode();
        if ins.is_invalid() {
            return None;
        }
        got.push(ins);
    }
    let kept = got.iter().take_while(|i| i.mnemonic() == Mnemonic::Lea && i.op0_register().is_gpr64()).count();
    let body = got.get(kept..kept + 5)?;
    let body_ok = body[0].mnemonic() == Mnemonic::Mov
        && body[0].op0_register() == Register::EAX
        && body[0].op1_kind() == OpKind::Immediate32
        && body[0].immediate32() as i32 as i64 == delta
        && body[1].mnemonic() == Mnemonic::Xadd
        && body[1].has_lock_prefix()
        && body[1].op0_kind() == OpKind::Memory
        && same_memory(&body[1], &cas)
        && body[1].op1_register() == Register::EAX
        && body[2].mnemonic() == Mnemonic::Mov
        && body[2].op0_register() == Register::ECX
        && body[2].op1_register() == Register::EAX
        && body[3].mnemonic() == Mnemonic::Lea
        && body[3].op0_register() == reg
        && body[3].memory_base() == Register::RCX
        && body[3].memory_displacement64() as i64 == delta
        && body[4].mnemonic() == Mnemonic::Cmp
        && body[4].op0_register() == Register::ECX
        && body[4].op1_register() == Register::EAX
        && got[kept + 5..].iter().all(|i| i.mnemonic() == Mnemonic::Nop);
    body_ok.then_some(out)
}

/// Checked offline on build 1.0.2.1 (every function of `.pdata` decoded):
/// no branch but each loop's own `jne` lands inside a span, and no
/// function or unwind range begins or ends inside one; the image's hash
/// stands for that here.
fn install_cas_to_xadd(base: usize) {
    let mut patches = Vec::with_capacity(CAS_SITES.len());
    for site in &CAS_SITES {
        if bytes(base, site.at, site.old.len()) != site.old {
            tracing::warn!(at = format_args!("{:#x}", 0x1_4000_0000 + site.at), "LARP_CAS_TO_LOCK_ADD: a loop differs from build 1.0.2.1; none patched");
            return;
        }
        let Some(new) = xadd_patch((base + site.at) as u64, site.old) else {
            tracing::warn!(at = format_args!("{:#x}", 0x1_4000_0000 + site.at), "LARP_CAS_TO_LOCK_ADD: a loop is not of the expected shape; none patched");
            return;
        };
        patches.push(new);
    }
    let mut done = 0;
    for (site, new) in CAS_SITES.iter().zip(&patches) {
        // SAFETY: the image of this build, mapped at `base`; the span is
        // whole instructions only its own loop branches into, and the patch
        // whole instructions of the same length; no title code runs yet.
        if let Err(e) = unsafe { crate::loader::patch(base + site.at, site.old, new) } {
            tracing::warn!("LARP_CAS_TO_LOCK_ADD: {e}; the {done} loops patched are put back");
            for (site, new) in CAS_SITES.iter().zip(&patches).take(done) {
                // SAFETY: as above, the bytes just written.
                let _ = unsafe { crate::loader::patch(base + site.at, new, site.old) };
            }
            return;
        }
        done += 1;
    }
    tracing::info!("LARP_CAS_TO_LOCK_ADD: {done} compare-exchange add loops ([grcContext+0x12198]) are one lock xadd each");
}

// ---------------------------------------------------------------------------
// LARP_DIV4_PATCH: a 64-bit `div` by a constant 4 in `sub_144D9F200`.
// ---------------------------------------------------------------------------

/// `0x4d9f286..0x4d9f318`: the size lookup's call (`mov cl, 0x27`), the
/// divide, and the store of its low half only (`mov [rsp+0x38], eax`).
const DIV4_CODE: (usize, usize, u64) = (0x04d9_f286, 0x92, 0xb5d1_cc84_9260_9565);
/// `sub_144D9F3C0`: `cl` to a bit count from the read-only table at
/// `0x1461ed5b8` (`cl - 1` its index), nothing else.
const DIV4_HELPER: (usize, usize, u64) = (0x04d9_f3c0, 0x17, 0x860c_ed9d_5a00_6074);
const DIV4_TABLE_ENTRY: usize = 0x061e_d5b8 + 0x26 * 4;
/// The writes: the call and `mov ecx, eax` become `mov rax, r14; shr rax, 2`
/// (`r14` is the dividend `mov rax, r14` loads at `0x4d9f2da`), which is
/// then a no-op, as are `shr ecx, 3` and the `div`. `rdx` stays 0 (the
/// remainder was never read: `0x4d9f32d` calls a function that sets `rdx`
/// first, the other path does not read it), `rcx` is set at `0x4d9f2fb`
/// before any read, and the flags are set again before any read.
const DIV4_SITES: [(usize, &[u8], &[u8]); 4] = [
    (0x04d9_f2c9, &[0xE8, 0xF2, 0x00, 0x00, 0x00, 0x89, 0xC1], &[0x4C, 0x89, 0xF0, 0x48, 0xC1, 0xE8, 0x02]),
    (0x04d9_f2da, &[0x4C, 0x89, 0xF0], &[0x0F, 0x1F, 0x00]),
    (0x04d9_f2df, &[0xC1, 0xE9, 0x03], &[0x0F, 0x1F, 0x00]),
    (0x04d9_f2f8, &[0x48, 0xF7, 0xF1], &[0x0F, 0x1F, 0x00]),
];

fn install_div4(base: usize) {
    // SAFETY: the table is in the image's read-only data.
    let entry = unsafe { ((base + DIV4_TABLE_ENTRY) as *const u32).read_unaligned() };
    if !code_is(base, DIV4_CODE) || !code_is(base, DIV4_HELPER) || entry != 32 {
        tracing::warn!("LARP_DIV4_PATCH: sub_144D9F200 differs from build 1.0.2.1; not patched");
        return;
    }
    for (i, &(rva, old, new)) in DIV4_SITES.iter().enumerate() {
        // SAFETY: the image of this build, the code checked above; whole
        // instructions of the same length; no title code runs yet.
        if let Err(e) = unsafe { crate::loader::patch(base + rva, old, new) } {
            tracing::warn!("LARP_DIV4_PATCH: {e}; put back");
            for &(rva, old, new) in DIV4_SITES[..i].iter() {
                // SAFETY: as above, the bytes just written.
                let _ = unsafe { crate::loader::patch(base + rva, new, old) };
            }
            return;
        }
    }
    tracing::info!("LARP_DIV4_PATCH: sub_144D9F200's divide by 4 is a shift of all 64 bits");
}

// ---------------------------------------------------------------------------
// LARP_FAST_SCAN_4DA9EC0: the sparse walk of a context's pages.
// ---------------------------------------------------------------------------

/// `sub_144DA9EC0` whole: a call of `sub_144E8AA10(ctx)`, then for each word
/// of `ctx+0xdb40..ctx+0x12180` in order, if it is not zero,
/// `sub_144DA9F50(ctx, word)` and the word set to zero.
const SCAN_CODE: (usize, usize, u64) = (0x04da_9ec0, 0x81, 0x51f1_42e8_b01e_b41b);
const SCAN: usize = 0x04da_9ec0;
const SCAN_ENTRY: [u8; 6] = [0x56, 0x57, 0x48, 0x83, 0xEC, 0x28];
const SCAN_SETUP: usize = 0x04e8_aa10;
const SCAN_RELEASE: usize = 0x04da_9f50;
const SCAN_FIRST: usize = 0xdb40;
const SCAN_END: usize = 0x1_2180;
const SCAN_FLUSH_EVERY: u32 = 1024;

static ORIG_SCAN: AtomicUsize = AtomicUsize::new(0);

thread_local! {
    /// Calls and pages released not yet handed in.
    static SCAN_COUNTS: Cell<(u32, u32)> = const { Cell::new((0, 0)) };
}

/// The walk, 16 words (128 bytes) tested at once; a group with any word
/// set is walked word by word, each read when its turn comes, as the title
/// does. Returns how many were released.
///
/// # Safety
/// `ctx` is a context `release` may be called with, its words
/// `SCAN_FIRST..SCAN_END` readable and writable; AVX2 is present.
#[target_feature(enable = "avx2")]
unsafe fn scan_words(ctx: *mut u8, release: unsafe extern "system" fn(*mut u8, usize)) -> u32 {
    use std::arch::x86_64::{__m256i, _mm256_loadu_si256, _mm256_or_si256, _mm256_testz_si256};
    const WORDS: usize = (SCAN_END - SCAN_FIRST) / 8;
    const _: () = assert!(WORDS == 140 * 16 + 8);
    // SAFETY: the caller's promise; every word read is in the range.
    unsafe {
        let words = ctx.add(SCAN_FIRST) as *mut usize;
        let mut released = 0;
        let mut walk = |from: usize, to: usize| {
            for k in from..to {
                let word = words.add(k);
                let value = word.read_unaligned();
                if value != 0 {
                    release(ctx, value);
                    word.write_unaligned(0);
                    released += 1;
                }
            }
        };
        let mut k = 0;
        while k + 16 <= WORDS {
            let p = words.add(k) as *const __m256i;
            let any = _mm256_or_si256(
                _mm256_or_si256(_mm256_loadu_si256(p), _mm256_loadu_si256(p.add(1))),
                _mm256_or_si256(_mm256_loadu_si256(p.add(2)), _mm256_loadu_si256(p.add(3))),
            );
            if _mm256_testz_si256(any, any) == 0 {
                walk(k, k + 16);
            }
            k += 16;
        }
        let p = words.add(k) as *const __m256i;
        let any = _mm256_or_si256(_mm256_loadu_si256(p), _mm256_loadu_si256(p.add(1)));
        if _mm256_testz_si256(any, any) == 0 {
            walk(k, WORDS);
        }
        released
    }
}

/// In place of `sub_144DA9EC0(ctx)`.
extern "system" fn scan_hook(ctx: usize, b: usize, c: usize, d: usize) -> usize {
    let base = BASE.load(Ordering::Relaxed);
    // SAFETY: the title's functions as the walk calls them.
    let (setup, release) = unsafe {
        (
            std::mem::transmute::<usize, extern "system" fn(usize, usize, usize, usize) -> usize>(base + SCAN_SETUP),
            std::mem::transmute::<usize, unsafe extern "system" fn(*mut u8, usize)>(base + SCAN_RELEASE),
        )
    };
    let _ = (b, c, d);
    setup(ctx, 0, 0, 0);
    // SAFETY: the context the title passed; AVX2 checked at install.
    let released = unsafe { scan_words(ctx as *mut u8, release) };
    let _ = SCAN_COUNTS.try_with(|counts| {
        let (calls, pages) = counts.get();
        let (calls, pages) = (calls + 1, pages + released);
        if calls >= SCAN_FLUSH_EVERY {
            SCAN_CALLS.fetch_add(u64::from(calls), Ordering::Relaxed);
            SCAN_RELEASED.fetch_add(u64::from(pages), Ordering::Relaxed);
            counts.set((0, 0));
            maybe_report();
        } else {
            counts.set((calls, pages));
        }
    });
    0
}

fn install_fast_scan(base: usize) {
    if !std::arch::is_x86_feature_detected!("avx2") {
        tracing::warn!("LARP_FAST_SCAN_4DA9EC0: no AVX2; the title's walk stays");
        return;
    }
    if !code_is(base, SCAN_CODE) {
        tracing::warn!("LARP_FAST_SCAN_4DA9EC0: sub_144DA9EC0 differs from build 1.0.2.1; not replaced");
        return;
    }
    // SAFETY: the image of this build (the whole function checked), mapped
    // at `base`; its first six bytes are whole instructions no branch enters;
    // no title code runs yet.
    match unsafe { crate::loader::detour(base + SCAN, &SCAN_ENTRY, &[], scan_hook as *const () as usize, &ORIG_SCAN) } {
        Ok(()) => tracing::info!("LARP_FAST_SCAN_4DA9EC0: sub_144DA9EC0 walks its context 16 words at a time"),
        Err(e) => tracing::warn!("LARP_FAST_SCAN_4DA9EC0: not replaced ({e})"),
    }
}

// ---------------------------------------------------------------------------
// LARP_STREAM_BIT_TEST_OR: a test before the streaming bit's `lock or`.
// ---------------------------------------------------------------------------

/// `sub_144D9EDF0` whole (`0x4d9edf0..0x4d9ee50`, up to the next function),
/// the leaf that marks streaming index `edx & 0x0fffffff` in the bit set at
/// `[rcx + 0x58 + 0xa0 * (index % 503)]` (word `index / 503 / 32`), or for
/// index `0x0fffffff` sets `0x4000` in `[[rcx+0x7678] + 0x104948]`:
///
/// ```text
/// and edx, 0x0fffffff; cmp edx, 0x0fffffff; je .all
/// mov eax, edx; imul rax, rax, 0x104949cd; mov r8, rax; shr rax, 42; shr r8, 37
/// imul r9d, r8d, 0x1f7; sub edx, r9d; mov r9d, 1; lea rdx, [rdx+rdx*4]
/// shlx r8d, r9d, r8d; shl rdx, 5; mov rcx, [rcx+rdx+0x58]
/// lock or [rcx+rax*4], r8d; ret
/// .all: mov rax, [rcx+0x7678]; lock or dword [rax+0x104948], 0x4000; ret; int3 x3
/// ```
const STREAM_BIT: usize = 0x04d9_edf0;
const STREAM_BIT_LEN: usize = 96;
/// larp-more-better's blake3 of [`STREAM_BIT_ORIGINAL`] (a test checks it).
#[cfg(test)]
const STREAM_BIT_HASH: &str = "c3c8c94dc718b100c53d7b577a05f3e390fde2e24e20468b07f0943c6ea1158c";
const STREAM_BIT_ORIGINAL: [u8; STREAM_BIT_LEN] = [
    0x81, 0xe2, 0xff, 0xff, 0xff, 0x0f, 0x81, 0xfa, 0xff, 0xff, 0xff, 0x0f, 0x74, 0x3c, 0x89, 0xd0,
    0x48, 0x69, 0xc0, 0xcd, 0x49, 0x49, 0x10, 0x49, 0x89, 0xc0, 0x48, 0xc1, 0xe8, 0x2a, 0x49, 0xc1,
    0xe8, 0x25, 0x45, 0x69, 0xc8, 0xf7, 0x01, 0x00, 0x00, 0x44, 0x29, 0xca, 0x41, 0xb9, 0x01, 0x00,
    0x00, 0x00, 0x48, 0x8d, 0x14, 0x92, 0xc4, 0x42, 0x39, 0xf7, 0xc1, 0x48, 0xc1, 0xe2, 0x05, 0x48,
    0x8b, 0x4c, 0x11, 0x58, 0xf0, 0x44, 0x09, 0x04, 0x81, 0xc3, 0x48, 0x8b, 0x81, 0x78, 0x76, 0x00,
    0x00, 0xf0, 0x81, 0x88, 0x48, 0x49, 0x10, 0x00, 0x00, 0x40, 0x00, 0x00, 0xc3, 0xcc, 0xcc, 0xcc,
];
/// The same function with the mask made by `xor r9d, r9d; bts r9d, r8d`
/// (the same `1 << (r8d & 31)`, in `r9d`) and `test [rcx+rax*4], r9d;
/// jne ret` before the `lock or`; `.all` moves down two bytes, unchanged.
/// A skipped write is one a `lock or` at the moment of the test would have
/// made without effect, so every outcome is one the original allows, also
/// with other threads at the same word. What goes is the locked write's
/// full fence on that path. Only the leaf's scratch registers differ at the
/// return (`r8d` the bit index, `r9d` the mask), both volatile in the x64
/// calling convention.
const STREAM_BIT_PATCHED: [u8; STREAM_BIT_LEN] = [
    0x81, 0xe2, 0xff, 0xff, 0xff, 0x0f, 0x81, 0xfa, 0xff, 0xff, 0xff, 0x0f, 0x74, 0x3e, 0x89, 0xd0,
    0x48, 0x69, 0xc0, 0xcd, 0x49, 0x49, 0x10, 0x49, 0x89, 0xc0, 0x48, 0xc1, 0xe8, 0x2a, 0x49, 0xc1,
    0xe8, 0x25, 0x45, 0x69, 0xc8, 0xf7, 0x01, 0x00, 0x00, 0x44, 0x29, 0xca, 0x45, 0x31, 0xc9, 0x45,
    0x0f, 0xab, 0xc1, 0x48, 0x8d, 0x14, 0x92, 0x48, 0xc1, 0xe2, 0x05, 0x48, 0x8b, 0x4c, 0x11, 0x58,
    0x44, 0x85, 0x0c, 0x81, 0x75, 0x05, 0xf0, 0x44, 0x09, 0x0c, 0x81, 0xc3, 0x48, 0x8b, 0x81, 0x78,
    0x76, 0x00, 0x00, 0xf0, 0x81, 0x88, 0x48, 0x49, 0x10, 0x00, 0x00, 0x40, 0x00, 0x00, 0xc3, 0xcc,
];

fn install_stream_bit_test_or(base: usize) {
    let live = bytes(base, STREAM_BIT, STREAM_BIT_LEN);
    if live[0] == 0xE9 {
        tracing::warn!("LARP_STREAM_BIT_TEST_OR: sub_144D9EDF0 is already detoured by another hook; not patched");
        return;
    }
    if live != STREAM_BIT_ORIGINAL {
        tracing::warn!("LARP_STREAM_BIT_TEST_OR: sub_144D9EDF0 differs from build 1.0.2.1; not patched");
        return;
    }
    // SAFETY: the image of this build, the whole function checked above (it
    // ends at the next function; its only branch targets are inside it);
    // the same length; no title code runs yet.
    match unsafe { crate::loader::patch(base + STREAM_BIT, &STREAM_BIT_ORIGINAL, &STREAM_BIT_PATCHED) } {
        Ok(()) => tracing::info!("LARP_STREAM_BIT_TEST_OR: sub_144D9EDF0 tests a streaming bit before its lock or"),
        Err(e) => tracing::warn!("LARP_STREAM_BIT_TEST_OR: not patched ({e})"),
    }
}

// ---------------------------------------------------------------------------
// LARP_PRERENDER_PREFETCH: a prefetch in the pre-render bucket's loop.
// ---------------------------------------------------------------------------

/// `sub_144EEA9A0` whole (`0x4eea9a0..0x4eeaa6d`, up to the padding before
/// the next function), the pre-render bucket's worker: it claims record
/// indices one at a time (`lock xadd [bucket], 1`; bound `[bucket+4]`),
/// and for each present record (`[rbx + i*32 + 0xc] & 1`) calls the
/// record's object's function. The records are 32 bytes from `rbx`.
const PRERENDER: usize = 0x04ee_a9a0;
const PRERENDER_LEN: usize = 205;
/// larp-more-better's blake3 of [`PRERENDER_ORIGINAL`] (a test checks it).
#[cfg(test)]
const PRERENDER_HASH: &str = "45f47cb8dab55d69db4cbedb32a0707c35425df3fa9306bf026103bbe8940e01";
const PRERENDER_ORIGINAL: [u8; PRERENDER_LEN] = [
    0x41, 0x57, 0x41, 0x56, 0x41, 0x54, 0x56, 0x57, 0x53, 0x48, 0x83, 0xec, 0x28, 0xb8, 0x01, 0x00,
    0x00, 0x00, 0x8b, 0x3d, 0xdc, 0x3a, 0x8c, 0x02, 0x48, 0x8b, 0x1d, 0xa9, 0x37, 0x8c, 0x02, 0xf0,
    0x0f, 0xc1, 0x01, 0x3b, 0x41, 0x04, 0x0f, 0x83, 0x8f, 0x00, 0x00, 0x00, 0x48, 0x89, 0xce, 0x4c,
    0x8d, 0x35, 0xfa, 0xe8, 0x18, 0xfb, 0x4c, 0x8d, 0x3d, 0x03, 0x45, 0x1a, 0xfb, 0x4c, 0x8d, 0x25,
    0x8c, 0x00, 0x00, 0x00, 0xeb, 0x1d, 0x66, 0x2e, 0x0f, 0x1f, 0x84, 0x00, 0x00, 0x00, 0x00, 0x00,
    0xe8, 0xdb, 0xe8, 0x18, 0xfb, 0xb8, 0x01, 0x00, 0x00, 0x00, 0xf0, 0x0f, 0xc1, 0x06, 0x3b, 0x46,
    0x04, 0x73, 0x58, 0x89, 0xc0, 0x48, 0xc1, 0xe0, 0x05, 0xf6, 0x44, 0x03, 0x0c, 0x01, 0x74, 0x59,
    0x48, 0x8b, 0x14, 0x03, 0x48, 0x8b, 0x4a, 0x28, 0x48, 0x01, 0xd8, 0x41, 0x89, 0xf8, 0x4c, 0x8b,
    0x48, 0x10, 0x48, 0x8b, 0x01, 0x49, 0xc1, 0xe9, 0x08, 0x48, 0x8b, 0x40, 0x10, 0x4c, 0x39, 0xf0,
    0x74, 0xbe, 0x4c, 0x39, 0xf8, 0x74, 0x19, 0x4c, 0x39, 0xe0, 0x75, 0x1b, 0xe8, 0x2f, 0x00, 0x00,
    0x00, 0xeb, 0xb2, 0x66, 0x66, 0x66, 0x66, 0x2e, 0x0f, 0x1f, 0x84, 0x00, 0x00, 0x00, 0x00, 0x00,
    0xe8, 0x8b, 0x44, 0x1a, 0xfb, 0xeb, 0x9e, 0xff, 0xd0, 0xeb, 0x9a, 0x48, 0x83, 0xc4, 0x28, 0x5b,
    0x5f, 0x5e, 0x41, 0x5c, 0x41, 0x5e, 0x41, 0x5f, 0xc3, 0x31, 0xd2, 0xeb, 0xa7,
];
/// The record block `0x4eeaa03..0x4eeaa1b` and the absent path's jump back
/// into it (`0x4eeaa69`), as offsets in the function.
const PRERENDER_BLOCK: usize = 0x4eeaa03 - PRERENDER;
const PRERENDER_ABSENT: usize = 0x4eeaa69 - PRERENDER;
/// `mov eax, eax; shl rax, 5; test byte [rbx+rax+0xc], 1; je .absent;
/// mov rdx, [rbx+rax]; mov rcx, [rdx+0x28]; add rax, rbx` (a test checks
/// the function holds it).
#[cfg(test)]
const PRERENDER_BLOCK_OLD: [u8; 24] = [
    0x89, 0xc0, 0x48, 0xc1, 0xe0, 0x05, 0xf6, 0x44, 0x03, 0x0c, 0x01, 0x74, 0x59, 0x48, 0x8b, 0x14, 0x03, 0x48, 0x8b,
    0x4a, 0x28, 0x48, 0x01, 0xd8,
];
/// `shl rax, 5; add rax, rbx; prefetcht0 [rax+0x40]; test byte [rax+0xc], 1;
/// je .absent; mov rdx, [rax]; mov rcx, [rdx+0x28]`: the same record
/// address, the same `rdx`/`rcx`, with a hint for the record two on.
///
/// Exact: both edges into the block (the jump at `0x4eea9e4` and the
/// loop's fall-through at `0x4eeaa01`) come from a 32-bit `lock xadd` into
/// `eax`, which zero-extends `rax`, so the `mov eax, eax` does nothing; the
/// flags the moved `add` set are overwritten by the `shr r9, 8` at
/// `0x4eeaa25` before anything reads them (only `mov`s between); a
/// prefetch never faults and changes no state the title can see. The only
/// branch into the block's inside is the absent path's (`xor edx, edx; jmp
/// 0x4eeaa14`), which moves with it to the same instruction (`mov rcx,
/// [rdx+0x28]`); no other branch of the image lands inside (checked over
/// every function of the image's exception table, iced-x86).
const PRERENDER_BLOCK_NEW: [u8; 24] = [
    0x48, 0xc1, 0xe0, 0x05, 0x48, 0x01, 0xd8, 0x0f, 0x18, 0x48, 0x40, 0xf6, 0x40, 0x0c, 0x01, 0x74, 0x55, 0x48, 0x8b,
    0x10, 0x48, 0x8b, 0x4a, 0x28,
];
/// `xor edx, edx; jmp 0x4eeaa14` before, `jmp 0x4eeaa17` after.
#[cfg(test)]
const PRERENDER_ABSENT_OLD: [u8; 4] = [0x31, 0xd2, 0xeb, 0xa7];
const PRERENDER_ABSENT_NEW: [u8; 4] = [0x31, 0xd2, 0xeb, 0xaa];

/// [`PRERENDER_ORIGINAL`] with the block and the absent jump changed.
fn prerender_patched() -> [u8; PRERENDER_LEN] {
    let mut code = PRERENDER_ORIGINAL;
    code[PRERENDER_BLOCK..PRERENDER_BLOCK + PRERENDER_BLOCK_NEW.len()].copy_from_slice(&PRERENDER_BLOCK_NEW);
    code[PRERENDER_ABSENT..PRERENDER_ABSENT + PRERENDER_ABSENT_NEW.len()].copy_from_slice(&PRERENDER_ABSENT_NEW);
    code
}

fn install_prerender_prefetch(base: usize) {
    let live = bytes(base, PRERENDER, PRERENDER_LEN);
    if live[0] == 0xE9 {
        tracing::warn!("LARP_PRERENDER_PREFETCH: sub_144EEA9A0 is already detoured by another hook; not patched");
        return;
    }
    if live != PRERENDER_ORIGINAL {
        tracing::warn!("LARP_PRERENDER_PREFETCH: sub_144EEA9A0 differs from build 1.0.2.1; not patched");
        return;
    }
    // SAFETY: the image of this build, the whole function checked above
    // (both changed spans and every byte around them); the same length,
    // written at once; no title code runs yet.
    match unsafe { crate::loader::patch(base + PRERENDER, &PRERENDER_ORIGINAL, &prerender_patched()) } {
        Ok(()) => tracing::info!("LARP_PRERENDER_PREFETCH: sub_144EEA9A0 prefetches the record two on"),
        Err(e) => tracing::warn!("LARP_PRERENDER_PREFETCH: not patched ({e})"),
    }
}

// ---------------------------------------------------------------------------

/// Writes the patches whose switches are on, on the image of build 1.0.2.1
/// at `base`. Call after every other hook of the title's code and before
/// the title runs.
pub fn install(hash: &str, base: usize) {
    let pso = crate::switch::word("LARP_PSO_CACHE", &["1", "on", "true", "yes", "verify", "0", "off", "false", "no"])
        .filter(|w| !["0", "off", "false", "no"].iter().any(|off| off.eq_ignore_ascii_case(w)));
    // csr: the renderer here (upstream's) owns the title's pipeline lookup (`render/engine.rs` PIPELINE), so the cache has nothing to sit in
    // front of; asked for, it says so and stays out.
    let pso = pso.and_then(|_| {
        tracing::info!("LARP_PSO_CACHE: not placed here, the renderer replaces the title's pipeline lookup");
        None::<&str>
    });
    let cas = crate::switch::on("LARP_CAS_TO_LOCK_ADD");
    let div4 = crate::switch::on("LARP_DIV4_PATCH");
    let scan = crate::switch::on("LARP_FAST_SCAN_4DA9EC0");
    let stream_bit = crate::switch::on("LARP_STREAM_BIT_TEST_OR");
    let prerender = crate::switch::on("LARP_PRERENDER_PREFETCH");
    if pso.is_none() && !cas && !div4 && !scan && !stream_bit && !prerender {
        return;
    }
    if hash != RETAIL {
        tracing::warn!("title code patches (LARP_PSO_CACHE, LARP_CAS_TO_LOCK_ADD, LARP_DIV4_PATCH, LARP_FAST_SCAN_4DA9EC0, LARP_STREAM_BIT_TEST_OR, LARP_PRERENDER_PREFETCH): only for build 1.0.2.1; none written");
        return;
    }
    BASE.store(base, Ordering::Relaxed);
    let _ = STARTED.set(Instant::now());
    if let Some(word) = pso {
        install_pso_cache(base, word.eq_ignore_ascii_case("verify"));
    }
    if cas {
        install_cas_to_xadd(base);
    }
    if div4 {
        install_div4(base);
    }
    if scan {
        install_fast_scan(base);
    }
    if stream_bit {
        install_stream_bit_test_or(base);
    }
    if prerender {
        install_prerender_prefetch(base);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_loop_becomes_one_xadd_of_the_same_length() {
        for site in &CAS_SITES {
            let ip = 0x1_4000_0000 + site.at as u64;
            let new = xadd_patch(ip, site.old).unwrap_or_else(|| panic!("{:#x}", site.at));
            assert_eq!(new.len(), site.old.len());
        }
    }

    /// The source's full-preserving patches, where ours keeps the same shape
    /// (no-op filling aside).
    #[test]
    fn the_sources_full_patches_are_ours() {
        let theirs: [(usize, &[u8]); 4] = [
            (0x0009_43c4, &[0xB8, 0x00, 0x00, 0x00, 0x04, 0xF0, 0x41, 0x0F, 0xC1, 0x07, 0x89, 0xC1, 0x44, 0x8D, 0x81, 0x00, 0x00, 0x00, 0x04, 0x39, 0xC1]),
            (0x0013_e39d, &[0xB8, 0x00, 0x00, 0x00, 0x04, 0xF0, 0x41, 0x0F, 0xC1, 0x04, 0x24, 0x89, 0xC1, 0x44, 0x8D, 0x81, 0x00, 0x00, 0x00, 0x04, 0x39, 0xC1]),
            (0x0248_cb24, &[0xB8, 0x00, 0x00, 0x00, 0x04, 0xF0, 0x41, 0x0F, 0xC1, 0x45, 0x00, 0x89, 0xC1, 0x8D, 0x91, 0x00, 0x00, 0x00, 0x04, 0x39, 0xC1]),
            (0x0555_e881, &[0xB8, 0x00, 0x00, 0x00, 0x04, 0xF0, 0x41, 0x0F, 0xC1, 0x04, 0x24, 0x89, 0xC1, 0x8D, 0x91, 0x00, 0x00, 0x00, 0x04, 0x39, 0xC1]),
        ];
        for (at, want) in theirs {
            let site = CAS_SITES.iter().find(|s| s.at == at).unwrap();
            let new = xadd_patch(0x1_4000_0000 + at as u64, site.old).unwrap();
            assert_eq!(&new[..want.len()], want, "{at:#x}");
        }
    }

    #[test]
    fn a_lea_before_the_loop_is_kept_first() {
        let site = CAS_SITES.iter().find(|s| s.at == 0x0325_b220).unwrap();
        let new = xadd_patch(0x1_4325_b220, site.old).unwrap();
        // lea rdi, [rbx+0x12a8]; mov eax, 0x4000000; lock xadd [rsi], eax;
        // mov ecx, eax; lea edx, [rcx+0x4000000]; cmp ecx, eax; nop.
        assert_eq!(
            new,
            [
                0x48, 0x8D, 0xBB, 0xA8, 0x12, 0x00, 0x00, 0xB8, 0x00, 0x00, 0x00, 0x04, 0xF0, 0x0F, 0xC1, 0x06, 0x89, 0xC1, 0x8D,
                0x91, 0x00, 0x00, 0x00, 0x04, 0x39, 0xC1, 0x90
            ]
        );
    }

    #[test]
    fn other_shapes_are_refused() {
        let site = &CAS_SITES[2];
        // The `jne` aimed elsewhere.
        let mut bad = site.old.to_vec();
        *bad.last_mut().unwrap() = 0xF0;
        assert!(xadd_patch(0x1_4000_0000 + site.at as u64, &bad).is_none());
        // `cmp ecx, eax` replaced by `cmp ecx, edx`.
        let mut bad = site.old.to_vec();
        let at = bad.len() - 5;
        bad[at] = 0xD1;
        assert!(xadd_patch(0x1_4000_0000 + site.at as u64, &bad).is_none());
        // A store before the loop.
        let mut bad = vec![0x89, 0x07];
        bad.extend_from_slice(site.old);
        assert!(xadd_patch(0x1_4000_0000 + site.at as u64 - 2, &bad).is_none());
    }

    #[test]
    fn the_div4_writes_decode_as_meant() {
        use iced_x86::{Decoder, DecoderOptions, Mnemonic, Register};
        let mut d = Decoder::with_ip(64, DIV4_SITES[0].2, 0, DecoderOptions::NONE);
        let mov = d.decode();
        let shr = d.decode();
        assert_eq!((mov.mnemonic(), mov.op0_register(), mov.op1_register()), (Mnemonic::Mov, Register::RAX, Register::R14));
        assert_eq!((shr.mnemonic(), shr.op0_register(), shr.immediate8()), (Mnemonic::Shr, Register::RAX, 2));
        for &(_, old, new) in &DIV4_SITES {
            assert_eq!(old.len(), new.len());
        }
        for &(_, _, new) in &DIV4_SITES[1..] {
            assert_eq!(Decoder::with_ip(64, new, 0, DecoderOptions::NONE).decode().mnemonic(), Mnemonic::Nop);
        }
        // The arithmetic: the low half of the quotient for any dividend.
        for x in [0u64, 3, 0x80, 0xffff_ffff, 0x1_0000_0000, 0x3_ffff_fffc, u64::MAX] {
            assert_eq!((x >> 2) as u32, (x / 4) as u32);
        }
    }

    thread_local! {
        static RELEASED: RefCell<Vec<(usize, usize)>> = const { RefCell::new(Vec::new()) };
    }

    unsafe extern "system" fn record(ctx: *mut u8, value: usize) {
        RELEASED.with(|r| r.borrow_mut().push((ctx as usize, value)));
    }

    #[test]
    fn the_walk_releases_what_the_titles_does_in_its_order() {
        if !std::arch::is_x86_feature_detected!("avx2") {
            return;
        }
        let mut ctx = vec![0u8; SCAN_END + 64];
        let set = |ctx: &mut [u8], word: usize, value: u64| {
            let at = SCAN_FIRST + word * 8;
            ctx[at..at + 8].copy_from_slice(&value.to_le_bytes());
        };
        let words = (SCAN_END - SCAN_FIRST) / 8;
        for (i, w) in [0, 1, 15, 16, 17, 500, 2239, 2240, 2246, 2247].into_iter().enumerate() {
            set(&mut ctx, w, 0x1000 + i as u64);
        }
        // Outside the range: never released.
        ctx[SCAN_FIRST - 8..SCAN_FIRST].copy_from_slice(&7u64.to_le_bytes());
        ctx[SCAN_END..SCAN_END + 8].copy_from_slice(&9u64.to_le_bytes());
        let expected: Vec<(usize, usize)> = (0..words)
            .filter_map(|w| {
                let at = SCAN_FIRST + w * 8;
                let v = u64::from_le_bytes(ctx[at..at + 8].try_into().unwrap());
                (v != 0).then_some((ctx.as_ptr() as usize, v as usize))
            })
            .collect();
        RELEASED.with(|r| r.borrow_mut().clear());
        // SAFETY: the buffer covers the range; AVX2 checked.
        let n = unsafe { scan_words(ctx.as_mut_ptr(), record) };
        assert_eq!(n as usize, expected.len());
        assert_eq!(RELEASED.with(|r| r.borrow().clone()), expected);
        assert!(ctx[SCAN_FIRST..SCAN_END].iter().all(|&b| b == 0));
        assert_eq!(u64::from_le_bytes(ctx[SCAN_FIRST - 8..SCAN_FIRST].try_into().unwrap()), 7);
        assert_eq!(u64::from_le_bytes(ctx[SCAN_END..SCAN_END + 8].try_into().unwrap()), 9);
    }

    /// A fake title: a descriptor and the tables it reads.
    struct Fake {
        cap: u32,
        ptr: usize,
        blend: Vec<usize>,
        ds: Vec<usize>,
        rs: Vec<usize>,
        fallback: u16,
        format: Vec<u64>,
        states: Vec<[u64; 2]>,
        prog: [u64; 14],
        desc: [u8; 32],
    }

    impl Fake {
        fn new() -> Box<Self> {
            let mut f = Box::new(Self {
                cap: 16,
                ptr: 1,
                blend: vec![0; BLEND_SLOTS],
                ds: vec![0; DS_SLOTS],
                rs: vec![0; RS_SLOTS],
                fallback: 2,
                format: (0..256u64).map(|i| 0xf000 + i).collect(),
                states: (0..8u64).map(|i| [0, 0x5000 + i]).collect(),
                prog: [0; 14],
                desc: [0; 32],
            });
            for i in 0..8 {
                let at = &f.states[i] as *const [u64; 2] as usize;
                f.blend[i] = at;
                f.ds[i] = at;
                f.rs[i] = at;
            }
            f.prog[13] = 0xabcd;
            let prog = f.prog.as_ptr() as usize;
            f.desc[..8].copy_from_slice(&prog.to_le_bytes());
            f.desc[0x10] = 1;
            f.desc[0x12] = 3;
            f.desc[0x14] = 4;
            f.desc[0x15] = 0x85;
            f.desc[0x16] = 7;
            f.desc[0x17] = 9;
            f.desc[0x1f] = 1;
            f
        }

        fn tables(&self) -> PsoTables {
            PsoTables {
                cap: &self.cap as *const u32 as usize,
                ptr: &self.ptr as *const usize as usize,
                blend: self.blend.as_ptr() as usize,
                ds: self.ds.as_ptr() as usize,
                rs: self.rs.as_ptr() as usize,
                ds_fallback: &self.fallback as *const u16 as usize,
                format: self.format.as_ptr() as usize,
            }
        }

        fn key(&self) -> Option<PsoKey> {
            // SAFETY: the fake's own words.
            unsafe { self.tables().key(self.desc.as_ptr(), 1) }
        }
    }

    #[test]
    fn the_key_is_read_where_the_lookup_reads() {
        let mut f = Fake::new();
        let key = f.key().unwrap();
        assert_eq!(
            key,
            PsoKey {
                prog: 0xabcd,
                blend: 0x5001,
                ds: 0x5003,
                rs: 0x5004,
                tail: 1 << 56,
                format_a: 0xf007,
                format_b: 0xf005,
                low: 9 | 1 << 8,
            }
        );
        // No depth format: the fallback state.
        f.desc[0x1f] = 0;
        assert_eq!(f.key().unwrap().ds, 0x5002);
        f.desc[0x1f] = 1;
        // A format table entry changed in place changes the key.
        f.format[7] = 0x1234;
        assert_ne!(f.key().unwrap(), key);
        f.format[7] = 0xf007;
        // A state's content hash, not its slot, is keyed.
        f.states[1][1] = 0x6001;
        assert_eq!(f.key().unwrap().blend, 0x6001);
        f.states[1][1] = 0x5001;
        // Own vertex declaration: passed to the title.
        let decl = [0u8; 0x60];
        f.prog[1] = decl.as_ptr() as usize as u64;
        f.desc[8] = 1;
        assert!(f.key().is_none());
        // Unless the declaration says it is a plain one (bit 4 of byte 0x56).
        let mut plain = [0u8; 0x60];
        plain[0x56] = 0x10;
        f.prog[1] = plain.as_ptr() as usize as u64;
        assert!(f.key().is_some());
        // Out of the source's bounds, or a null state: passed.
        f.desc[0x14] = RS_SLOTS as u8;
        assert!(f.key().is_none());
        f.desc[0x14] = 20;
        assert!(f.key().is_none());
    }

    #[test]
    fn hits_are_the_titles_answer_and_a_teardown_forgets() {
        let f = Fake::new();
        let tables = f.tables();
        let calls = Cell::new(0);
        let title = |_: *const u8, _: u8| {
            calls.set(calls.get() + 1);
            0x7700 + calls.get()
        };
        // SAFETY: the fake's own words.
        let first = unsafe { pso_lookup(&tables, f.desc.as_ptr(), 0, title) };
        let again = unsafe { pso_lookup(&tables, f.desc.as_ptr(), 0, title) };
        assert_eq!((first, again, calls.get()), (0x7701, 0x7701, 1));
        // A synchronous build always reaches the title.
        let sync = unsafe { pso_lookup(&tables, f.desc.as_ptr(), 1, title) };
        assert_eq!((sync, calls.get()), (0x7702, 2));
        bump_pso_gen();
        let after = unsafe { pso_lookup(&tables, f.desc.as_ptr(), 0, title) };
        assert_eq!((after, calls.get()), (0x7703, 3));
    }

    #[test]
    fn a_full_set_replaces_the_way_not_last_used() {
        let mut c = PsoCache::new();
        let key = |prog: u64| PsoKey { prog, low: 1 << 8, ..PsoKey::default() };
        // Three keys of one set.
        let s = key(1).set();
        let mut same: Vec<u64> = (1..10_000u64).filter(|&p| key(p).set() == s).take(3).collect();
        let (a, b, d) = (same.remove(0), same.remove(0), same.remove(0));
        c.put(&key(a), 1);
        c.put(&key(b), 2);
        assert_eq!(c.find(&key(a)), 1);
        c.put(&key(d), 3);
        assert_eq!((c.find(&key(a)), c.find(&key(b)), c.find(&key(d))), (1, 0, 3));
        // An empty way never matches a key (its `low` is 0).
        assert_eq!(PsoCache::new().find(&PsoKey { low: 0, ..PsoKey::default() }), 0);
    }

    /// The streaming-bit patch is larp-more-better's (their hashes), and
    /// decodes to the original's instructions with the test put in: the
    /// same mask, the `lock or` only when the bit is clear, both returns and
    /// `.all` reached as before, nothing past the function.
    #[test]
    fn the_streaming_bit_patch_tests_before_its_lock_or() {
        use iced_x86::{Decoder, DecoderOptions, Mnemonic as M, Register as R};
        assert_eq!(blake3::hash(&STREAM_BIT_ORIGINAL).to_hex().as_str(), STREAM_BIT_HASH);
        assert_eq!(
            blake3::hash(&STREAM_BIT_PATCHED).to_hex().as_str(),
            "2ea18b165e1d1921a34b7fd931c0680dc414112391c9bd02697800708082ed39"
        );
        let ip = 0x1_4000_0000 + STREAM_BIT as u64;
        // (offset, mnemonic, branch target offset or 0, lock prefix, first two registers).
        let decode = |code: &[u8]| -> Vec<(u64, M, u64, bool, [R; 2])> {
            Decoder::with_ip(64, code, ip, DecoderOptions::NONE)
                .into_iter()
                .map(|i| {
                    let target = if i.is_jcc_short_or_near() { i.near_branch_target() - ip } else { 0 };
                    (i.ip() - ip, i.mnemonic(), target, i.has_lock_prefix(), [i.op0_register(), i.op1_register()])
                })
                .collect()
        };
        let patched = decode(&STREAM_BIT_PATCHED);
        let shape: Vec<(u64, M, u64, bool)> = patched.iter().map(|&(o, m, t, l, _)| (o, m, t, l)).collect();
        assert_eq!(
            shape,
            [
                (0x00, M::And, 0, false),
                (0x06, M::Cmp, 0, false),
                (0x0c, M::Je, 0x4c, false),
                (0x0e, M::Mov, 0, false),
                (0x10, M::Imul, 0, false),
                (0x17, M::Mov, 0, false),
                (0x1a, M::Shr, 0, false),
                (0x1e, M::Shr, 0, false),
                (0x22, M::Imul, 0, false),
                (0x29, M::Sub, 0, false),
                (0x2c, M::Xor, 0, false),
                (0x2f, M::Bts, 0, false),
                (0x33, M::Lea, 0, false),
                (0x37, M::Shl, 0, false),
                (0x3b, M::Mov, 0, false),
                (0x40, M::Test, 0, false),
                (0x44, M::Jne, 0x4b, false),
                (0x46, M::Or, 0, true),
                (0x4b, M::Ret, 0, false),
                (0x4c, M::Mov, 0, false),
                (0x53, M::Or, 0, true),
                (0x5e, M::Ret, 0, false),
                (0x5f, M::Int3, 0, false),
            ]
        );
        // The mask is made in r9d from the bit index in r8d, and tested and
        // or-ed from r9d.
        assert_eq!(patched[10].4, [R::R9D, R::R9D]);
        assert_eq!(patched[11].4, [R::R9D, R::R8D]);
        assert_eq!(patched[15].4[1], R::R9D);
        assert_eq!(patched[17].4[1], R::R9D);
        let original = decode(&STREAM_BIT_ORIGINAL);
        assert_eq!((original[2].1, original[2].2), (M::Je, 0x4a));
        assert_eq!((original[15].0, original[15].1, original[15].3, original[15].4[1]), (0x44, M::Or, true, R::R8D));
        // The `.all` path is the same instructions, two bytes on.
        assert_eq!(&STREAM_BIT_ORIGINAL[0x4a..0x5d], &STREAM_BIT_PATCHED[0x4c..0x5f]);
    }

    /// The pre-render prefetch is larp-more-better's (their hash of the
    /// function), and the patched function decodes to the same instructions
    /// outside the block, the block to the same loads with the hint put in,
    /// and every branch to the same place (the absent path's to the same
    /// `mov rcx, [rdx+0x28]`).
    #[test]
    fn the_prerender_prefetch_keeps_every_load_and_branch() {
        use iced_x86::{Decoder, DecoderOptions, Instruction, Mnemonic as M};
        assert_eq!(blake3::hash(&PRERENDER_ORIGINAL).to_hex().as_str(), PRERENDER_HASH);
        assert_eq!(&PRERENDER_ORIGINAL[PRERENDER_BLOCK..PRERENDER_BLOCK + 24], &PRERENDER_BLOCK_OLD);
        assert_eq!(&PRERENDER_ORIGINAL[PRERENDER_ABSENT..PRERENDER_ABSENT + 4], &PRERENDER_ABSENT_OLD);
        let ip = 0x1_4000_0000 + PRERENDER as u64;
        let decode = |code: &[u8]| -> Vec<Instruction> { Decoder::with_ip(64, code, ip, DecoderOptions::NONE).into_iter().collect() };
        let (old, new) = (decode(&PRERENDER_ORIGINAL), decode(&prerender_patched()));
        assert!(old.iter().chain(&new).all(|i| !i.is_invalid()));
        let at = |v: &[Instruction], off: usize| v.iter().find(|i| i.ip() == ip + off as u64).copied().unwrap();
        let block = PRERENDER_BLOCK as u64..(PRERENDER_BLOCK + 24) as u64;
        // Outside the block: the same instructions at the same places, the
        // absent jump aside.
        let outside = |v: &[Instruction]| -> Vec<(u64, M)> {
            v.iter().filter(|i| !block.contains(&(i.ip() - ip))).map(|i| (i.ip() - ip, i.mnemonic())).collect()
        };
        assert_eq!(outside(&old), outside(&new));
        for (o, n) in old.iter().zip(&new).filter(|(o, _)| !block.contains(&(o.ip() - ip))) {
            if o.ip() - ip != (PRERENDER_ABSENT + 2) as u64 {
                assert_eq!(o.near_branch_target(), n.near_branch_target(), "{:#x}", o.ip());
            }
        }
        // The block: the same loads, the hint added, the `mov eax, eax` gone.
        let shape = |v: &[Instruction]| -> Vec<M> { v.iter().filter(|i| block.contains(&(i.ip() - ip))).map(Instruction::mnemonic).collect() };
        assert_eq!(shape(&old), [M::Mov, M::Shl, M::Test, M::Je, M::Mov, M::Mov, M::Add]);
        assert_eq!(shape(&new), [M::Shl, M::Add, M::Prefetcht0, M::Test, M::Je, M::Mov, M::Mov]);
        let je = |v: &[Instruction]| v.iter().find(|i| block.contains(&(i.ip() - ip)) && i.mnemonic() == M::Je).unwrap().near_branch_target();
        assert_eq!(je(&old), je(&new));
        assert_eq!(je(&new), ip + PRERENDER_ABSENT as u64);
        // The absent path lands on `mov rcx, [rdx+0x28]` in both.
        for v in [&old, &new] {
            let jmp = at(v, PRERENDER_ABSENT + 2);
            assert_eq!(jmp.mnemonic(), M::Jmp);
            let target = v.iter().find(|i| i.ip() == jmp.near_branch_target()).unwrap();
            assert_eq!(target.code(), iced_x86::Code::Mov_r64_rm64);
            assert_eq!((target.op0_register(), target.memory_base(), target.memory_displacement64()), (iced_x86::Register::RCX, iced_x86::Register::RDX, 0x28));
        }
        // Both reach the block's end with the next instruction where it was.
        assert_eq!(at(&old, PRERENDER_BLOCK + 24).ip(), at(&new, PRERENDER_BLOCK + 24).ip());
    }
}
