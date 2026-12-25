//! Two opt-in helpers for the game's reads (`csr-pc` `system/reads.rs`), both off: measure first (load time, hitches).
//!
//! **The inflate cache** (`LARP_INFLATE_CACHE=1`): the bytes a zlib read from a file unpacked to, kept in RAM for this run, so the same read
//! again is a copy, with no read of its source and no unpacking. An entry is keyed by what decides its bytes: the file (its name, size and
//! time of writing), the source offset and size and the destination size, hashed (BLAKE3). Each entry carries the BLAKE3 of its bytes; a hit is
//! served only when its length is the destination's and its hash checks (`LARP_INFLATE_CACHE_VERIFY=0` leaves the content hash out; the length
//! check stays), else it is dropped and the read is done as without the cache. At most `LARP_INFLATE_CACHE_MB` (512) of unpacked bytes are
//! held, the least recently used going first; one entry larger than an eighth of that is not kept. A read that failed is never kept. The
//! packed textures are not here: upstream keeps those on disk already (`<cache>/dstorage`).
//!
//! **Read-ahead** (`LARP_STREAM_READ_AHEAD=1`): as a worker takes a read, the next waiting read from the same file is hinted to Windows
//! (`PrefetchVirtualMemory` on a temporary view of at most 1 MiB, unmapped at once), so it reads it into its file cache beside the running
//! one. Nothing is kept in the process: the pages are the system's standby cache.
//!
//! Ported from larp (`larp-hle` `dstorage/inflate_cache.rs`, LRU policy; `dstorage/prefetch.rs`, from Tequila's `LARP_DSTORAGE_PREFETCH`,
//! GPL-3.0-or-later). Not here: larp's S3-FIFO policy, `auto` size and its simulated curve (`LARP_INFLATE_CACHE_POLICY`, `_CURVE`): with the
//! cache off by default, they wait for a measurement that asks for them.
use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};

/// What decides an entry's bytes.
pub struct Key<'a> {
    pub file: &'a str,
    pub file_bytes: u64,
    pub file_time: u64,
    pub at: u64,
    pub stored: u32,
    pub bytes: u32,
}

impl Key<'_> {
    fn hash(&self) -> [u8; 32] {
        let mut h = blake3::Hasher::new();
        h.update(&(self.file.len() as u64).to_le_bytes());
        h.update(self.file.as_bytes());
        for n in [self.file_bytes, self.file_time, self.at, u64::from(self.stored), u64::from(self.bytes)] {
            h.update(&n.to_le_bytes());
        }
        *h.finalize().as_bytes()
    }
}

struct Entry {
    bytes: Box<[u8]>,
    sum: Option<[u8; 32]>,
    used: u64,
}

#[derive(Default)]
struct Cache {
    entries: HashMap<[u8; 32], Entry>,
    /// Entries by when they were last used.
    order: BTreeMap<u64, [u8; 32]>,
    held: usize,
    clock: u64,
}

impl Cache {
    fn get(&mut self, key: &[u8; 32], out: &mut [u8], verify: bool) -> Option<usize> {
        let entry = self.entries.get(key)?;
        let good = entry.bytes.len() == out.len() && (!verify || entry.sum.is_none_or(|sum| sum == *blake3::hash(&entry.bytes).as_bytes()));
        if !good {
            self.remove(key);
            return None;
        }
        self.clock += 1;
        let clock = self.clock;
        let entry = self.entries.get_mut(key)?;
        out.copy_from_slice(&entry.bytes);
        let was = std::mem::replace(&mut entry.used, clock);
        self.order.remove(&was);
        self.order.insert(clock, *key);
        Some(out.len())
    }

    fn keep(&mut self, key: [u8; 32], bytes: &[u8], limit: usize, verify: bool) {
        if bytes.is_empty() || bytes.len() > limit / 8 || self.entries.contains_key(&key) {
            return;
        }
        while self.held + bytes.len() > limit {
            let Some((_, oldest)) = self.order.pop_first() else { break };
            if let Some(gone) = self.entries.remove(&oldest) {
                self.held -= gone.bytes.len();
            }
        }
        self.clock += 1;
        self.held += bytes.len();
        self.order.insert(self.clock, key);
        self.entries.insert(key, Entry { bytes: bytes.into(), sum: verify.then(|| *blake3::hash(bytes).as_bytes()), used: self.clock });
    }

    fn remove(&mut self, key: &[u8; 32]) {
        if let Some(gone) = self.entries.remove(key) {
            self.order.remove(&gone.used);
            self.held -= gone.bytes.len();
        }
    }
}

struct Settings {
    limit: usize,
    verify: bool,
}

fn settings() -> Option<&'static Settings> {
    static SETTINGS: OnceLock<Option<Settings>> = OnceLock::new();
    SETTINGS
        .get_or_init(|| {
            if !csr_core::switch::on("LARP_INFLATE_CACHE") {
                return None;
            }
            let mb = std::env::var("LARP_INFLATE_CACHE_MB").ok().and_then(|v| v.trim().parse::<usize>().ok()).filter(|&mb| mb > 0).unwrap_or(512);
            let verify = std::env::var_os("LARP_INFLATE_CACHE_VERIFY").is_none() || csr_core::switch::on("LARP_INFLATE_CACHE_VERIFY");
            tracing::info!("reads: the inflate cache keeps up to {mb} MiB of unpacked reads in RAM (LARP_INFLATE_CACHE=1, verify {verify})");
            Some(Settings { limit: mb << 20, verify })
        })
        .as_ref()
}

static CACHE: Mutex<Option<Cache>> = Mutex::new(None);
/// Hits, misses, and bytes served from the cache.
static COUNTS: [AtomicU64; 3] = [const { AtomicU64::new(0) }; 3];

/// Before unpacking a zlib read from a file into `out`: its bytes from the cache, and how many, or None (switch off, or not there).
pub fn cached(key: &Key<'_>, out: &mut [u8]) -> Option<usize> {
    let settings = settings()?;
    let mut cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    let got = cache.get_or_insert_default().get(&key.hash(), out, settings.verify);
    let (counter, n) = got.map_or((1, 0), |n| (0, n));
    COUNTS[counter].fetch_add(1, Relaxed);
    COUNTS[2].fetch_add(n as u64, Relaxed);
    got
}

/// After a zlib read from a file unpacked to `bytes` whole: kept for the next time.
pub fn keep(key: &Key<'_>, bytes: &[u8]) {
    let Some(settings) = settings() else { return };
    let mut cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    cache.get_or_insert_default().keep(key.hash(), bytes, settings.limit, settings.verify);
}

/// For the reads' line in the log: hits, misses, MiB served; None with the cache off.
pub fn line() -> Option<String> {
    settings()?;
    let [hits, misses, bytes] = COUNTS.each_ref().map(|c| c.load(Relaxed));
    Some(format!("inflate cache {hits} hits, {misses} misses, {} MiB served", bytes >> 20))
}

/// Whether read-ahead is asked for (`LARP_STREAM_READ_AHEAD=1`), read once.
pub fn read_ahead_on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let on = csr_core::switch::on("LARP_STREAM_READ_AHEAD");
        if on {
            tracing::info!("reads: the next waiting read of a file is hinted to Windows as one begins (LARP_STREAM_READ_AHEAD=1)");
        }
        on
    })
}

/// Hints to Windows that `bytes` of the file `handle` from `at` on are read soon (at most 1 MiB of them): it reads them into its cache.
///
/// # Safety
/// `handle` is an open handle of a file with read access, or null.
pub unsafe fn hint(handle: windows_sys::Win32::Foundation::HANDLE, at: u64, bytes: u64) {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Memory::{
        CreateFileMappingW, FILE_MAP_READ, MEMORY_MAPPED_VIEW_ADDRESS, MapViewOfFile, PAGE_READONLY, PrefetchVirtualMemory, UnmapViewOfFile,
        WIN32_MEMORY_RANGE_ENTRY,
    };
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    const MOST: u64 = 1 << 20;
    const GRAIN: u64 = 64 << 10;
    if bytes == 0 {
        return;
    }
    let start = at & !(GRAIN - 1);
    let len = (at + bytes.min(MOST) - start) as usize;
    // SAFETY: the caller's handle; a mapping and a view of ours, let go before returning.
    unsafe {
        let mapping = CreateFileMappingW(handle, std::ptr::null(), PAGE_READONLY, 0, 0, std::ptr::null());
        if mapping.is_null() {
            return;
        }
        let view = MapViewOfFile(mapping, FILE_MAP_READ, (start >> 32) as u32, start as u32, len);
        if !view.Value.is_null() {
            let range = WIN32_MEMORY_RANGE_ENTRY { VirtualAddress: view.Value, NumberOfBytes: len };
            PrefetchVirtualMemory(GetCurrentProcess(), 1, &range, 0);
            UnmapViewOfFile(MEMORY_MAPPED_VIEW_ADDRESS { Value: view.Value });
        }
        CloseHandle(mapping);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(at: u64) -> [u8; 32] {
        Key { file: "a.rpf", file_bytes: 10, file_time: 1, at, stored: 4, bytes: 8 }.hash()
    }

    #[test]
    fn a_key_differs_in_every_part() {
        let base = Key { file: "a", file_bytes: 1, file_time: 2, at: 3, stored: 4, bytes: 5 };
        let all = [
            Key { file: "b", ..base },
            Key { file_bytes: 9, ..base },
            Key { file_time: 9, ..base },
            Key { at: 9, ..base },
            Key { stored: 9, ..base },
            Key { bytes: 9, ..base },
        ];
        for other in all {
            assert_ne!(other.hash(), base.hash());
        }
    }

    #[test]
    fn hits_copy_and_the_least_recently_used_goes_first() {
        let mut cache = Cache::default();
        let limit = 8 * 64;
        for at in 0..8 {
            cache.keep(key(at), &[at as u8; 64], limit, true);
        }
        let mut out = [0u8; 64];
        assert_eq!(cache.get(&key(0), &mut out, true), Some(64));
        assert_eq!(out, [0u8; 64]);
        // Room for one more: the oldest unused (1) goes, the one just used (0) stays.
        cache.keep(key(8), &[8; 64], limit, true);
        assert!(cache.get(&key(1), &mut out, true).is_none());
        assert!(cache.get(&key(0), &mut out, true).is_some());
        assert_eq!(cache.held, limit);
    }

    #[test]
    fn a_wrong_length_or_a_damaged_entry_is_dropped() {
        let mut cache = Cache::default();
        cache.keep(key(1), &[1; 32], 1 << 20, true);
        let mut short = [0u8; 16];
        assert!(cache.get(&key(1), &mut short, true).is_none());
        assert!(cache.entries.is_empty() && cache.held == 0);
        cache.keep(key(2), &[2; 32], 1 << 20, true);
        cache.entries.get_mut(&key(2)).unwrap().bytes[0] = 9;
        assert!(cache.get(&key(2), &mut [0u8; 32], true).is_none());
    }

    #[test]
    fn an_entry_over_an_eighth_is_not_kept() {
        let mut cache = Cache::default();
        cache.keep(key(1), &[1; 200], 1024, false);
        assert!(cache.entries.is_empty());
    }

    #[test]
    fn a_hint_on_a_file_of_ours_does_no_harm() {
        use std::os::windows::io::AsRawHandle;
        let path = std::env::temp_dir().join(format!("csr-read-ahead-{}", std::process::id()));
        std::fs::write(&path, vec![7u8; 300 << 10]).unwrap();
        let file = std::fs::File::open(&path).unwrap();
        // SAFETY: our open file.
        unsafe {
            hint(file.as_raw_handle(), 100 << 10, 150 << 10);
            hint(file.as_raw_handle(), 0, 0);
        }
        drop(file);
        let _ = std::fs::remove_file(path);
    }
}
