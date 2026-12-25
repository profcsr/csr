//! Four of the title's job functions replaced whole by native code of ours
//! (from PengVIn's `apps/pengvin/src/title/native_jobs.rs`, GPL-3.0-or-later),
//! each checked against the title's own code to leave the same memory and
//! return the same values:
//!
//! - `index_lookup`: the same open-addressed probe, without the title's
//!   flag juggling;
//! - `release_dependencies`: the title adds 127 (all ones) to each 7-bit
//!   bit-sliced counter, a carry chain; ours subtracts 1, a borrow chain.
//!   Modulo 128 both are the counter less one, so every plane's bits are
//!   the same; ours takes 32 bytes a step where the title takes 16;
//! - `recycle_buckets`: the same free-list pushes in the same order
//!   (buckets ascending, each chain from its head); ours finds the used
//!   buckets 16 at a time and keeps the list head in a register;
//! - `sphere_select`: the title's own AVX2 + FMA arithmetic (the same two
//!   fused multiply-adds in the same order, `<=` ordered), the same
//!   compaction table (each row's lanes past the inside points name a point
//!   outside, so they store zeros) and, as the title's, eight lanes stored at
//!   every block, a block with no point inside too. PengVIn skips that
//!   store; ours keeps it, so the bytes past the count are the title's.
//!
//! The tests run scalar transcriptions of the title's disassembly and these
//! on random inputs and compare every byte. On by default when the processor
//! has AVX2 (and FMA and POPCNT for `sphere_select`); `LARP_NATIVE_JOBS=0`
//! keeps the title's own.

use std::arch::x86_64::*;

/// Places the replacements in the image at `base`, if it is the build with
/// them. Each function's whole body is compared first; a function that
/// differs keeps the title's code.
pub fn install(blake3_hex: &str, base: usize) {
    if std::env::var_os("LARP_NATIVE_JOBS").is_some() && !crate::switch::on("LARP_NATIVE_JOBS") {
        tracing::info!("native jobs: off (LARP_NATIVE_JOBS=0), the title's own run");
        return;
    }
    let Some(jobs) = crate::tables::native_jobs(blake3_hex) else {
        tracing::debug!("native jobs: none for this build");
        return;
    };
    if !is_x86_feature_detected!("avx2") {
        tracing::info!("native jobs: this processor has no AVX2, the title's own run");
        return;
    }
    let fma = is_x86_feature_detected!("fma") && is_x86_feature_detected!("popcnt");
    let places = [
        ("index_lookup", jobs.index_lookup, lookup as *const () as usize, true),
        ("release_dependencies", jobs.release_dependencies, release_dependencies as *const () as usize, true),
        ("recycle_buckets", jobs.recycle_buckets, recycle as *const () as usize, true),
        ("sphere_select", jobs.sphere_select, select as *const () as usize, fma),
    ];
    let mut placed = Vec::new();
    for (name, job, with, can) in places {
        if !can {
            tracing::info!("native jobs: {name} kept (no FMA or POPCNT)");
            continue;
        }
        let at = base + job.function.rva;
        // SAFETY: the table is for this exact image (its hash), mapped at
        // `base`; `len` bytes of code from `at`.
        let body = unsafe { std::slice::from_raw_parts(at as *const u8, job.len) };
        if fnv1a(body) != job.fnv1a {
            tracing::warn!("native jobs: {name} at title+{:#x} is other code; the title's own runs", job.function.rva);
            continue;
        }
        // SAFETY: as above; no title code runs yet, and the replacement
        // does all the function did (the module's comment, the tests).
        match unsafe { crate::loader::replace(at, job.function.entry, with) } {
            Ok(()) => placed.push(name),
            Err(e) => tracing::warn!("native jobs: {name} at title+{:#x} not placed: {e}; the title's own runs", job.function.rva),
        }
    }
    tracing::info!(?placed, "native jobs: title functions replaced by exact native code (LARP_NATIVE_JOBS=0 keeps the title's)");
}

/// FNV-1a, 64-bit.
fn fnv1a(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h, &b| (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3))
}

#[derive(Clone, Copy)]
#[repr(C)]
struct Spheres {
    count: i32,
    x: *const f32,
    y: *const f32,
    z: *const f32,
    radius_squared: *const f32,
}

#[repr(align(64))]
struct Lookup([[u8; 8]; 256]);

/// The compaction table: row `mask` lists the set lanes of `mask` in order,
/// then repeats its lowest clear lane (outside, so it stores zeros). The
/// title's table (32-bit entries at title+0x65F23A0) holds these same lanes
/// in every row.
static PACK: Lookup = {
    let mut rows = [[0; 8]; 256];
    let mut mask = 0usize;
    while mask < 256 {
        let mut bits = mask;
        let mut row = [mask.trailing_ones() as u8; 8];
        let mut i = 0;
        while bits != 0 {
            row[i] = bits.trailing_zeros() as u8;
            bits &= bits - 1;
            i += 1;
        }
        rows[mask] = row;
        mask += 1;
    }
    Lookup(rows)
};

#[target_feature(enable = "avx2,fma,popcnt")]
unsafe extern "win64" fn select(
    indices: *mut u32,
    distances: *mut f32,
    written: u32,
    spheres: *const Spheres,
    first: u32,
    end: u32,
    center: *const f32,
) -> u32 {
    match end.checked_sub(first) {
        None | Some(0) => written,
        Some(1) => unsafe { compact::<1>(indices, distances, written, spheres, first, end, center) },
        Some(2) => unsafe { select_batches::<2>(indices, distances, written, spheres, first, end, center) },
        _ => unsafe { select_batches::<0>(indices, distances, written, spheres, first, end, center) },
    }
}

#[inline(never)]
#[target_feature(enable = "avx2,fma,popcnt")]
unsafe extern "win64" fn select_batches<const N: u32>(
    indices: *mut u32,
    distances: *mut f32,
    written: u32,
    spheres: *const Spheres,
    first: u32,
    end: u32,
    center: *const f32,
) -> u32 {
    unsafe { compact::<N>(indices, distances, written, spheres, first, end, center) }
}

/// Blocks `first..end` (or `N` of them), each eight points: those with
/// `d² <= r²` and an index below the count are appended, compacted, with
/// their `d²`; the eight lanes are stored at every block, as the title's.
#[inline(always)]
unsafe fn compact<const N: u32>(
    indices: *mut u32,
    distances: *mut f32,
    mut written: u32,
    spheres: *const Spheres,
    first: u32,
    end: u32,
    center: *const f32,
) -> u32 {
    unsafe {
        let spheres = *spheres;
        let count = _mm256_set1_epi32(spheres.count);
        let x = _mm256_set1_ps(*center);
        let y = _mm256_set1_ps(*center.add(1));
        let z = _mm256_set1_ps(*center.add(2));
        let lanes = _mm256_setr_epi32(0, 1, 2, 3, 4, 5, 6, 7);
        let mut ids = _mm256_or_si256(_mm256_set1_epi32(first.wrapping_shl(3) as i32), lanes);
        let blocks = if N == 0 { end - first } else { N };
        for i in 0..blocks {
            let start = (first + i) as usize * 8;
            let dx = _mm256_sub_ps(_mm256_loadu_ps(spheres.x.add(start)), x);
            let dy = _mm256_sub_ps(_mm256_loadu_ps(spheres.y.add(start)), y);
            let dz = _mm256_sub_ps(_mm256_loadu_ps(spheres.z.add(start)), z);
            // The title's: dx*dx, then dy*dy + that fused, then dz*dz + that fused.
            let xy = _mm256_fmadd_ps(dy, dy, _mm256_mul_ps(dx, dx));
            let d2 = _mm256_fmadd_ps(dz, dz, xy);
            let radius = _mm256_loadu_ps(spheres.radius_squared.add(start));
            let inside = _mm256_cmp_ps::<_CMP_LE_OS>(d2, radius);
            let valid = _mm256_and_ps(_mm256_castsi256_ps(_mm256_cmpgt_epi32(count, ids)), inside);
            let mask = _mm256_movemask_ps(valid) as u8;
            let order = _mm256_cvtepu8_epi32(_mm_loadl_epi64(PACK.0[usize::from(mask)].as_ptr().cast()));
            let positions = _mm256_and_si256(_mm256_castps_si256(valid), ids);
            let values = _mm256_and_ps(valid, d2);
            _mm256_storeu_si256(indices.add(written as usize).cast(), _mm256_permutevar8x32_epi32(positions, order));
            _mm256_storeu_ps(distances.add(written as usize), _mm256_permutevar8x32_ps(values, order));
            written = written.wrapping_add(mask.count_ones());
            ids = _mm256_add_epi32(ids, _mm256_set1_epi32(8));
        }
    }
    written
}

#[repr(C)]
struct Buckets {
    slots: *mut *mut Node,
    capacity: u32,
    _reserved: u32,
    count: u32,
    _storage: [u8; 20],
    free: *mut Node,
}

#[repr(C)]
struct Node {
    free_next: *mut Node,
    _payload: [u8; 24],
    next: *mut Node,
}

const _: () = {
    assert!(std::mem::offset_of!(Buckets, capacity) == 0x8);
    assert!(std::mem::offset_of!(Buckets, count) == 0x10);
    assert!(std::mem::offset_of!(Buckets, free) == 0x28);
    assert!(std::mem::offset_of!(Node, next) == 0x20);
};

/// Every bucket's chain pushed onto the free list (buckets ascending, each
/// chain from its head), each bucket emptied, until the table's count is
/// used up; then the count 0 and owner+0xF001C 0x3000. The title also
/// stores 0 over the empty buckets it passes: they are 0 already.
#[target_feature(enable = "avx2")]
unsafe extern "win64" fn recycle(owner: *mut u8) -> *mut Buckets {
    unsafe {
        let table = owner.add(0xf0010).cast::<*mut Buckets>().read();
        let capacity = (*table).capacity as usize;
        let mut left = (*table).count;
        if left != 0 && capacity != 0 {
            let slots = (*table).slots;
            let mut head = (*table).free;
            let mut i = 0;
            while left != 0 && capacity - i >= 16 {
                let mut used = 0;
                for j in (0..16).step_by(4) {
                    let row = _mm256_loadu_si256(slots.add(i + j).cast());
                    let empty = _mm256_cmpeq_epi64(row, _mm256_setzero_si256());
                    used |= (!(_mm256_movemask_pd(_mm256_castsi256_pd(empty)) as u32) & 15) << j;
                }
                while used != 0 && left != 0 {
                    let at = i + used.trailing_zeros() as usize;
                    used &= used - 1;
                    release_chain(slots.add(at), &mut head, &mut left);
                }
                i += 16;
            }
            while left != 0 && i < capacity {
                if !slots.add(i).read().is_null() {
                    release_chain(slots.add(i), &mut head, &mut left);
                }
                i += 1;
            }
            (*table).free = head;
        }
        (*table).count = 0;
        owner.add(0xf001c).cast::<u32>().write(0x3000);
        table
    }
}

#[inline(always)]
unsafe fn release_chain(slot: *mut *mut Node, head: &mut *mut Node, left: &mut u32) {
    unsafe {
        let mut node = slot.read();
        while !node.is_null() {
            let next = (*node).next;
            (*node).free_next = *head;
            *head = node;
            *left = left.wrapping_sub(1);
            node = next;
        }
        slot.write(std::ptr::null_mut());
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Pair {
    key: u32,
    value: u32,
}

#[repr(C)]
struct Indices {
    _header: [u8; 24],
    capacity: u32,
    entries: u32,
    slots: *const Pair,
    single: *const u8,
    _rest: [u8; 60],
    count: u16,
}

const _: () = {
    assert!(std::mem::offset_of!(Indices, capacity) == 0x18);
    assert!(std::mem::offset_of!(Indices, entries) == 0x1c);
    assert!(std::mem::offset_of!(Indices, slots) == 0x20);
    assert!(std::mem::offset_of!(Indices, single) == 0x28);
    assert!(std::mem::offset_of!(Indices, count) == 0x6c);
};

/// The value of `key`: with no entries, the key itself below the count, or
/// 0 for the one item's key; else the probe from `key & (capacity - 1)` on,
/// to the key or an empty slot (`u32::MAX`). `result` is written only when
/// found.
unsafe extern "win64" fn lookup(map: *const Indices, key: u32, result: *mut u32) -> bool {
    unsafe {
        if (*map).entries == 0 {
            let count = u32::from((*map).count);
            if key < count {
                result.write_unaligned(key);
                return true;
            }
            if count == 1 && (*map).single.add(0x1c).cast::<u32>().read_unaligned() == key {
                result.write_unaligned(0);
                return true;
            }
            return false;
        }
        let capacity = (*map).capacity;
        if key == u32::MAX || capacity == 0 {
            return false;
        }
        let mask = capacity - 1;
        let mut index = key & mask;
        let slots = (*map).slots;
        loop {
            let pair = slots.add(index as usize).read_unaligned();
            if pair.key == key {
                result.write_unaligned(pair.value);
                return true;
            }
            if pair.key == u32::MAX {
                return false;
            }
            index = (index + 1) & mask;
        }
    }
}

/// The job's row (0x220 bytes at `[graph+0x1AA0] + job * 0x220`) taken off
/// the counters bit-sliced over seven planes from graph+0x310, a borrow
/// chain; the eighth plane the counters not zero after; graph+0x1850 set.
#[target_feature(enable = "avx2")]
unsafe extern "win64" fn release_dependencies(graph: *mut u8, job: i16) {
    const STRIDE: usize = 0x220;
    unsafe {
        let rows = graph.add(0x1aa0).cast::<*const u8>().read();
        let row = rows.add(job as u32 as usize * STRIDE);
        let counts = graph.add(0x310);
        let update = |offset: usize, half: bool| {
            let load = |p: *const u8| {
                if half { _mm256_zextsi128_si256(_mm_loadu_si128(p.cast())) } else { _mm256_loadu_si256(p.cast()) }
            };
            let store = |p: *mut u8, value| {
                if half {
                    _mm_storeu_si128(p.cast(), _mm256_castsi256_si128(value));
                } else {
                    _mm256_storeu_si256(p.cast(), value);
                }
            };
            let mut borrow = load(row.add(offset));
            let mut pending = _mm256_setzero_si256();
            for bit in 0..7 {
                let plane = counts.add(bit * STRIDE + offset);
                let old = load(plane);
                let next = _mm256_xor_si256(old, borrow);
                borrow = _mm256_andnot_si256(old, borrow);
                pending = _mm256_or_si256(pending, next);
                store(plane, next);
            }
            store(counts.add(7 * STRIDE + offset), pending);
        };
        // 32-byte steps from a 32-byte boundary; the planes are 16-aligned
        // (the title's `movaps`), so at most a 16-byte step at each end.
        let head = counts.addr() & 16;
        if head != 0 {
            update(0, true);
        }
        for offset in (head..STRIDE - head).step_by(32) {
            update(offset, false);
        }
        if head != 0 {
            update(STRIDE - 16, true);
        }
        graph.add(0x1850).write(1);
    }
}

#[cfg(test)]
mod tests {
    //! Each reference is the title's code (its executable, 1.0.2.1)
    //! transcribed instruction by instruction from its disassembly.
    use super::*;

    struct Rng(u64);
    impl Rng {
        fn next(&mut self) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0
        }
        fn below(&mut self, n: u64) -> u64 {
            self.next() % n.max(1)
        }
    }

    fn avx2() -> bool {
        is_x86_feature_detected!("avx2") && is_x86_feature_detected!("fma") && is_x86_feature_detected!("popcnt")
    }

    /// title+0x47DC0.
    unsafe fn lookup_title(map: *const u8, key: u32, r8: *mut u32) -> bool {
        unsafe {
            let rd32 = |o: usize| map.add(o).cast::<u32>().read_unaligned();
            if rd32(0x1c) == 0 {
                let eax = u32::from(map.add(0x6c).cast::<u16>().read_unaligned());
                if eax == 1 {
                    if key == 0 {
                        r8.write_unaligned(0);
                        return true;
                    }
                    let rcx = map.add(0x28).cast::<*const u8>().read_unaligned();
                    if rcx.add(0x1c).cast::<u32>().read_unaligned() == key {
                        r8.write_unaligned(0);
                        return true;
                    }
                    return false;
                }
                if eax > key {
                    r8.write_unaligned(key);
                    return true;
                }
                return false;
            }
            if key == u32::MAX {
                return false;
            }
            let r9 = rd32(0x18);
            if r9 == 0 {
                return false;
            }
            let rax = map.add(0x20).cast::<*const u32>().read_unaligned();
            let mask = r9 - 1;
            let mut rcx = mask & key;
            let mut k = rax.add(rcx as usize * 2).read();
            let mut r10 = k != u32::MAX;
            if r10 && k != key {
                loop {
                    rcx = (rcx + 1) & mask;
                    k = rax.add(rcx as usize * 2).read();
                    r10 = k != u32::MAX;
                    if !r10 || k == key {
                        break;
                    }
                }
            }
            if !r10 {
                return false;
            }
            r8.write_unaligned(rax.add(rcx as usize * 2 + 1).read());
            true
        }
    }

    #[test]
    fn lookup_is_the_titles() {
        let mut rng = Rng(0x9e37_79b9_7f4a_7c15);
        for round in 0..20_000 {
            let cap = 1u32 << rng.below(6);
            let cap = if round % 50 == 0 { 0 } else { cap };
            let mut slots: Vec<Pair> = (0..cap.max(1)).map(|_| Pair { key: u32::MAX, value: 0 }).collect();
            // Fill some (never all, as the title's tables keep an empty slot).
            for _ in 0..rng.below(u64::from(cap)) {
                let key = rng.below(64) as u32;
                let mut i = key & cap.wrapping_sub(1);
                while slots[i as usize].key != u32::MAX && slots[i as usize].key != key {
                    i = (i + 1) & (cap - 1);
                }
                slots[i as usize] = Pair { key, value: rng.next() as u32 };
            }
            let mut single = [0u8; 0x20];
            single[0x1c..0x20].copy_from_slice(&(rng.below(4) as u32).to_le_bytes());
            let mut map = [0u8; 0x70];
            map[0x18..0x1c].copy_from_slice(&cap.to_le_bytes());
            let entries = if rng.below(3) == 0 { 0 } else { 1 + rng.below(9) as u32 };
            map[0x1c..0x20].copy_from_slice(&entries.to_le_bytes());
            map[0x20..0x28].copy_from_slice(&(slots.as_ptr() as u64).to_le_bytes());
            map[0x28..0x30].copy_from_slice(&(single.as_ptr() as u64).to_le_bytes());
            map[0x6c..0x6e].copy_from_slice(&(rng.below(4) as u16).to_le_bytes());
            let key = match rng.below(8) {
                0 => u32::MAX,
                _ => rng.below(70) as u32,
            };
            let (mut a, mut b) = (0xdead_beefu32, 0xdead_beefu32);
            // SAFETY: the map and its tables live across both calls.
            let (fa, fb) = unsafe { (lookup_title(map.as_ptr(), key, &mut a), lookup(map.as_ptr().cast(), key, &mut b)) };
            assert_eq!((fa, a), (fb, b), "round {round}, key {key}");
        }
    }

    /// title+0x4E53AD0, 16 bytes a step as the title's `xmm` registers, in
    /// two u64 lanes each (every operation is bitwise).
    unsafe fn release_title(graph: *mut u8, job: i16) {
        unsafe {
            let rows = graph.add(0x1aa0).cast::<*const u8>().read_unaligned();
            let row = rows.add((job as i64 as u64 & 0xffff_ffff) as usize * 0x220);
            let ld = |p: *const u8| p.cast::<u64>().read_unaligned();
            let st = |p: *mut u8, v: u64| p.cast::<u64>().write_unaligned(v);
            for o in (0..0x220).step_by(8) {
                let plane = |k: usize| graph.add(0x310 + k * 0x220 + o);
                let x0 = ld(row.add(o));
                let p0 = ld(plane(0));
                let mut xmm2 = p0 ^ x0;
                let mut xmm1 = p0 & x0;
                st(plane(0), xmm2);
                for k in 1..6 {
                    let xmm3 = ld(plane(k));
                    let xmm4 = xmm3 ^ x0;
                    let xmm3 = xmm3 & x0;
                    let xmm5 = xmm4 ^ xmm1;
                    xmm1 &= xmm4;
                    st(plane(k), xmm5);
                    xmm1 |= xmm3;
                    xmm2 |= xmm5;
                }
                xmm1 ^= ld(plane(6));
                let xmm0 = xmm1 ^ x0;
                st(plane(6), xmm0);
                st(plane(7), xmm0 | xmm2);
            }
            graph.add(0x1850).write(1);
        }
    }

    #[test]
    fn release_dependencies_is_the_titles() {
        if !avx2() {
            return;
        }
        let mut rng = Rng(0x1234_5678_9abc_def1);
        const SIZE: usize = 0x1ab0;
        for round in 0..400 {
            let jobs = 1 + rng.below(8) as usize;
            let rows: Vec<u8> = (0..jobs * 0x220).map(|_| rng.next() as u8 & rng.next() as u8).collect();
            // The planes (graph+0x310) on a 32-byte boundary, or 16 past one.
            let planes_at = if round % 2 == 0 { 0 } else { 16 };
            let seed = rng.next() | 1;
            let graph = |buffer: &mut Vec<u8>| -> usize {
                let at = (0..32).find(|s| (buffer.as_ptr() as usize + s + 0x310) % 32 == planes_at).unwrap();
                let mut bytes = Rng(seed);
                buffer[at..at + SIZE].iter_mut().for_each(|v| *v = bytes.next() as u8);
                buffer[at + 0x1aa0..at + 0x1aa8].copy_from_slice(&(rows.as_ptr() as u64).to_le_bytes());
                at
            };
            let (mut a, mut b) = (vec![0u8; SIZE + 32], vec![0u8; SIZE + 32]);
            let (at_a, at_b) = (graph(&mut a), graph(&mut b));
            let job = rng.below(jobs as u64) as i16;
            // SAFETY: both graphs hold the planes and the row pointer; the
            // rows hold `jobs` rows.
            unsafe {
                release_title(a.as_mut_ptr().add(at_a), job);
                release_dependencies(b.as_mut_ptr().add(at_b), job);
            }
            assert!(a[at_a..at_a + SIZE] == b[at_b..at_b + SIZE], "round {round}");
        }
    }

    /// title+0x55AE100: the free list as built, the buckets, count and mark.
    unsafe fn recycle_title(rcx: *mut u8) -> *mut u8 {
        unsafe {
            let rax = rcx.add(0xf0010).cast::<*mut u8>().read_unaligned();
            let edx = u64::from(rax.add(8).cast::<u32>().read());
            if edx != 0 {
                let mut r8d = rax.add(0x10).cast::<u32>().read();
                if r8d != 0 {
                    let mut r9 = 0u64;
                    loop {
                        let r11 = rax.cast::<*mut *mut u8>().read();
                        let mut r10 = r11.add(r9 as usize).read();
                        if !r10.is_null() {
                            loop {
                                let head = rax.add(0x28).cast::<*mut u8>().read();
                                let rsi = r10.add(0x20).cast::<*mut u8>().read();
                                r10.cast::<*mut u8>().write(head);
                                rax.add(0x28).cast::<*mut u8>().write(r10);
                                r8d = r8d.wrapping_sub(1);
                                r10 = rsi;
                                if r10.is_null() {
                                    break;
                                }
                            }
                        }
                        let r11 = rax.cast::<*mut *mut u8>().read();
                        r11.add(r9 as usize).write(std::ptr::null_mut());
                        r9 += 1;
                        let more = r8d != 0;
                        if r9 >= edx || !more {
                            break;
                        }
                    }
                }
            }
            rax.add(0x10).cast::<u32>().write(0);
            rcx.add(0xf001c).cast::<u32>().write(0x3000);
            rax
        }
    }

    /// One table's world: nodes (0x28 bytes each), buckets, the table,
    /// and the owner's last 16 bytes of 0xF0020.
    struct World {
        nodes: Vec<[u64; 5]>,
        slots: Vec<u64>,
        table: [u64; 6],
        owner: Vec<u8>,
    }

    impl World {
        fn new(capacity: usize, chains: &[usize], count: u32, free: u64) -> Box<Self> {
            let mut w = Box::new(World { nodes: vec![[0x1111; 5]; chains.len().max(1)], slots: vec![0; capacity.max(1)], table: [0; 6], owner: vec![0; 0xf0020] });
            if capacity != 0 {
                for (i, &c) in chains.iter().enumerate() {
                    // Pushed at its chain's head.
                    w.nodes[i][4] = w.slots[c];
                    w.slots[c] = &w.nodes[i] as *const _ as u64;
                }
            }
            w.table = [w.slots.as_mut_ptr() as u64, capacity as u64, u64::from(count), 0, 0, free];
            let table = w.table.as_mut_ptr() as u64;
            w.owner[0xf0010..0xf0018].copy_from_slice(&table.to_le_bytes());
            w
        }

        /// A pointer as the node it names, other values as they are.
        fn name(&self, p: u64) -> (bool, u64) {
            let base = self.nodes.as_ptr() as u64;
            let end = base + 40 * self.nodes.len() as u64;
            if (base..end).contains(&p) { (true, (p - base) / 40) } else { (false, p) }
        }
    }

    #[test]
    fn recycle_buckets_is_the_titles() {
        if !avx2() {
            return;
        }
        let mut rng = Rng(0x0bad_cafe_f00d_1234);
        for round in 0..1500 {
            let capacity = rng.below(70) as usize;
            let nodes = rng.below(120) as usize;
            let chains: Vec<usize> = (0..nodes).map(|_| rng.below(capacity.max(1) as u64) as usize).collect();
            let actual = if capacity == 0 { 0 } else { nodes };
            // The count as the nodes, a few short, or small.
            let count = match rng.below(4) {
                0 => actual.saturating_sub(rng.below(5) as usize),
                1 => rng.below(4) as usize,
                _ => actual,
            } as u32;
            let free = rng.next();
            let (mut a, mut b) = (World::new(capacity, &chains, count, free), World::new(capacity, &chains, count, free));
            // SAFETY: each owner names its table, its buckets and nodes.
            let (ra, rb) = unsafe { (recycle_title(a.owner.as_mut_ptr()), recycle(b.owner.as_mut_ptr()).cast::<u8>()) };
            assert_eq!(ra as usize, a.table.as_ptr() as usize);
            assert_eq!(rb as usize, b.table.as_ptr() as usize);
            assert_eq!(a.name(a.table[5]), b.name(b.table[5]), "round {round}: the free list's head");
            assert_eq!(a.table[1..5], b.table[1..5], "round {round}: capacity, count");
            assert_eq!(a.owner[0xf0018..], b.owner[0xf0018..], "round {round}: owner");
            let named = |w: &World, v: &[u64]| v.iter().map(|&p| w.name(p)).collect::<Vec<_>>();
            assert_eq!(named(&a, &a.slots), named(&b, &b.slots), "round {round}: buckets");
            for (x, y) in a.nodes.iter().zip(&b.nodes) {
                assert_eq!(named(&a, x), named(&b, y), "round {round}: a node");
            }
        }
    }

    /// title+0x54C03E0, a lane at a time: the title's FMA order, `<=`
    /// ordered, the count compared signed, and eight lanes stored at every
    /// block (the inside ones in order, zeros after).
    #[allow(clippy::too_many_arguments)]
    fn select_title(indices: &mut [u32], distances: &mut [f32], mut written: u32, count: i32, pts: [&[f32]; 4], first: u32, end: u32, c: [f32; 3]) -> u32 {
        for block in first..end {
            let mut lanes_i = [0u32; 8];
            let mut lanes_d = [0f32; 8];
            let mut n = 0;
            for l in 0..8 {
                let at = block as usize * 8 + l;
                let id = (block << 3) | l as u32;
                let dx = pts[0][at] - c[0];
                let dy = pts[1][at] - c[1];
                let dz = pts[2][at] - c[2];
                let d2 = dz.mul_add(dz, dy.mul_add(dy, dx * dx));
                if d2 <= pts[3][at] && count > id as i32 {
                    lanes_i[n] = id;
                    lanes_d[n] = d2;
                    n += 1;
                }
            }
            indices[written as usize..written as usize + 8].copy_from_slice(&lanes_i);
            distances[written as usize..written as usize + 8].copy_from_slice(&lanes_d);
            written += n as u32;
        }
        written
    }

    #[test]
    fn sphere_select_is_the_titles() {
        if !avx2() {
            return;
        }
        let mut rng = Rng(0x5eed_5eed_5eed_5eed);
        let f = |rng: &mut Rng, round: usize| -> f32 {
            match rng.below(16) {
                // Points on and near the boundary, specials.
                0 => f32::NAN,
                1 => -0.0,
                2 => f32::INFINITY,
                _ if round.is_multiple_of(3) => (rng.below(9) as f32 - 4.0) * 0.5,
                _ => (rng.next() as u32 as f32 / u32::MAX as f32 - 0.5) * 20.0,
            }
        };
        for round in 0..5000 {
            let blocks = 1 + rng.below(6) as usize;
            let n = blocks * 8;
            let pts: Vec<Vec<f32>> = (0..4).map(|k| (0..n).map(|_| if k == 3 { f(&mut rng, round).abs() } else { f(&mut rng, round) }).collect()).collect();
            let first = rng.below(blocks as u64 + 1) as u32;
            let end = (first + rng.below(blocks as u64 + 1) as u32).min(blocks as u32);
            let end = if rng.below(10) == 0 { first.saturating_sub(1) } else { end };
            let count = rng.below(n as u64 + 4) as i32 - 2;
            let c = [f(&mut rng, round), f(&mut rng, round), f(&mut rng, round)];
            let written = rng.below(5) as u32;
            let len = n + 16;
            let junk: Vec<u32> = (0..len).map(|_| rng.next() as u32).collect();
            let (mut ia, mut ib) = (junk.clone(), junk.clone());
            let (mut da, mut db): (Vec<f32>, Vec<f32>) = (junk.iter().map(|&j| f32::from_bits(j)).collect(), junk.iter().map(|&j| f32::from_bits(j)).collect());
            let wa = select_title(&mut ia, &mut da, written, count, [&pts[0], &pts[1], &pts[2], &pts[3]], first, end, c);
            let spheres = Spheres { count, x: pts[0].as_ptr(), y: pts[1].as_ptr(), z: pts[2].as_ptr(), radius_squared: pts[3].as_ptr() };
            // SAFETY: the points hold `blocks` blocks; the outputs room for
            // eight lanes past every block's start.
            let wb = unsafe { select(ib.as_mut_ptr(), db.as_mut_ptr(), written, &spheres, first, end, c.as_ptr()) };
            assert_eq!(wa, wb, "round {round}");
            assert_eq!(ia, ib, "round {round}: indices");
            assert_eq!(da.iter().map(|v| v.to_bits()).collect::<Vec<_>>(), db.iter().map(|v| v.to_bits()).collect::<Vec<_>>(), "round {round}: distances");
        }
    }

    #[test]
    fn fnv1a_is_the_reference() {
        assert_eq!(fnv1a(b""), 0xcbf2_9ce4_8422_2325);
        assert_eq!(fnv1a(b"a"), 0xaf63_dc4c_8601_ec8c);
    }
}
