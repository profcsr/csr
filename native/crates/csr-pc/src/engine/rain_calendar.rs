//! Two fixes for the rain of the title's weather calendar (larp #5574), both off unless asked:
//!
//! - `LARP_WEATHER_RAIN_SKY=1|N` ([`sky`]): the seasons' types named for rain (drizzle, shower, rain...) draw the sky of a type without rain,
//!   whose clouds leave the rain map almost empty over the player, so their rain is barely made while a mission's rain rains. With `1` each such
//!   type's sky preset (+0x28 of its entry) is the base type's of its name, with `N` (2-167) type N's (36: the mission's rain). Only those
//!   pointers change, in memory: the calendar, the save and everything else stay. A table loaded anew is changed again; one the checks refuse
//!   is left as it is; a rain type shown waits up to two minutes before its sky changes.
//! - `LARP_WEATHER_RAIN_LINEAR=1` ([`cover`], `LARP_WEATHER_RAIN_LINEAR_EXP` in [0.25, 1), 0.5 unless set): the rain map's coverage `K` (+0x82c of
//!   the weather density pass's constant block, which the compute program 6336cb3769fc53d7 reads as `sat(sat(2K + M - 1) * D)`) is sent to the
//!   card as `K^EXP` inside (0, 1): at the seasons' downpour of 0.6 the `2K - 1` term is 0.55 instead of 0.2; 0 and 1 stay. A copy of the block
//!   is sent, per thread; the title's block is never written.
//!
//! Both are byte-checked against this build before anything is placed (`csr_game::hooks`'s weather table names the same script lock).
//!
//! From our earlier larp (picks155x `crates/larp-hle/src/weather_rain.rs`, `weather_rain/rain_sky.rs`, `weather_rain/rain_linear.rs`, after larp
//! #5574), GPL-3.0-or-later. A different fix than [`super::rain`] (free-roam rain) and [`super::weather`] (the stuck calendar), and
//! compatible with both. Not watched in play here.
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::*};

use csr_loader::callhook::{self, Regs};

/// The frame's call of the weather update (+0x2370f50, from +0xb0c990): the sky's step runs just before it.
const UPDATE_CALL: usize = 0x00b0_c9bd;
const UPDATE: usize = 0x0237_0f50;
/// The script mutex every weather script command takes, and its lock and unlock (`fn(mutex)`), with their first bytes.
const SCRIPT_MUTEX: usize = 0x0aad_44e0;
const SCRIPT_LOCK: (usize, &[u8]) = (0x4b40, &[0x41, 0x57, 0x41, 0x56, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xec, 0x28, 0x8b, 0x69, 0x1c]);
const SCRIPT_UNLOCK: (usize, &[u8]) = (0x04d9_dab0, &[0x48, 0x8b, 0x01, 0xff, 0x49, 0x10, 0x75, 0x2a]);

fn on(name: &str) -> bool {
    std::env::var(name).is_ok_and(|v| v.trim() == "1")
}

/// Whether the title's code at `rva` is `bytes`.
///
/// # Safety
/// The program of this build is mapped at `base`.
unsafe fn is(base: usize, (rva, bytes): (usize, &[u8])) -> bool {
    // SAFETY: by contract: the title's code.
    unsafe { std::slice::from_raw_parts((base + rva) as *const u8, bytes.len()) == bytes }
}

/// Places what is asked; nothing when nothing is.
///
/// # Safety
/// See [`super::install`].
pub(super) unsafe fn install(base: usize) {
    if on("LARP_WEATHER_RAIN_LINEAR") {
        // SAFETY: by contract.
        unsafe { cover::install(base, std::env::var("LARP_WEATHER_RAIN_LINEAR_EXP").ok().as_deref()) };
    }
    let mode = sky::mode(std::env::var("LARP_WEATHER_RAIN_SKY").ok().as_deref());
    if mode != sky::Mode::Off {
        // SAFETY: by contract.
        unsafe { sky::install(base, mode) };
    }
}

pub(super) mod sky {
    use std::sync::Mutex;
    use std::time::{Duration, Instant};

    use super::*;

    /// A type's entry, its sky preset and its info (whose first word is the hash of the type's name).
    const ENTRY: usize = 0x38;
    const PRESET: usize = 0x28;
    const INFO: usize = 0x30;
    /// This build's counts: types, presets, infos.
    const TYPES: u32 = 168;
    const PRESETS: u32 = 25;
    const INFOS: u32 = 26;
    /// The base types, whose hash is their name's and their preset's.
    const BASE_TYPES: usize = 16;
    /// The weather manager's globals: the counts, the presets' and the types' tables, the types shown (the blend's two, the transition's
    /// target, the pin, the script's pair).
    const TYPE_COUNT: usize = 0x0ab4_5e80;
    const PRESET_COUNT: usize = 0x0ab4_5e84;
    const INFO_COUNT: usize = 0x0ab4_5e88;
    const TYPES_AT: usize = 0x0ab4_5eb8;
    const SHOWN: [usize; 6] = [0x0ab4_6190, 0x0ab4_6194, 0x0ab4_61b0, 0x0ab4_61cc, 0x0ab4_61e8, 0x0ab4_61ec];
    const CHECK_EVERY: Duration = Duration::from_secs(1);
    const HOLD_AT_MOST: Duration = Duration::from_secs(120);

    /// The title's name hash (lower case, one at a time).
    pub(super) const fn hash(name: &str) -> u32 {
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

    /// The seasons' rain names, and the base type whose preset each takes.
    const RAIN: [(&str, &str); 7] = [
        ("DRIZZLE", "DRIZZLE"),
        ("SHOWER", "SHOWER"),
        ("RAIN", "RAIN"),
        ("THUNDER", "THUNDER"),
        ("THUNDERSTORM", "THUNDERSTORM"),
        // (No base type of these names: the nearest.)
        ("HEAVYRAIN", "RAIN"),
        ("TROPICALSTORM", "THUNDERSTORM"),
    ];
    /// Base types checked by hash before anything is written, beside those `RAIN` names.
    const SENTINELS: [&str; 3] = ["SUNNY", "CLOUDS", "OVERCAST"];

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub(in crate::engine) enum Mode {
        Off,
        /// Each rain type takes the preset of the base type of its name.
        Base,
        /// Every rain type takes type N's.
        Type(u32),
    }

    pub(in crate::engine) fn mode(value: Option<&str>) -> Mode {
        match value.map(str::trim) {
            Some("1") => Mode::Base,
            Some(v) => match v.parse::<u32>() {
                Ok(n) if (2..TYPES).contains(&n) => Mode::Type(n),
                _ => Mode::Off,
            },
            None => Mode::Off,
        }
    }

    /// The title's memory as the plan reads it (a made-up one in the tests).
    pub(super) trait Mem {
        /// `out` from `at`; false where it is not all readable.
        fn read(&self, at: usize, out: &mut [u8]) -> bool;
        /// 8 bytes at `at`; false where they cannot be written.
        fn write_ptr(&mut self, at: usize, value: usize) -> bool;
    }

    fn u32_at(mem: &impl Mem, at: usize) -> Option<u32> {
        let mut b = [0; 4];
        mem.read(at, &mut b).then(|| u32::from_le_bytes(b))
    }

    fn usize_at(mem: &impl Mem, at: usize) -> Option<usize> {
        let mut b = [0; 8];
        mem.read(at, &mut b).then(|| u64::from_le_bytes(b) as usize)
    }

    /// The table as the manager's globals give it: where it is, and the counts.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub(super) struct Print {
        pub(super) table: usize,
        pub(super) count: u32,
        pub(super) preset_count: u32,
        pub(super) info_count: u32,
    }

    #[derive(Clone, Copy, Debug, Default)]
    struct Entry {
        hash: u32,
        preset: usize,
        info: usize,
    }

    /// One change: the type, its preset, ours.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub(super) struct Change {
        pub(super) index: usize,
        pub(super) original: usize,
        pub(super) ours: usize,
    }

    /// Why nothing was written.
    #[derive(Debug, PartialEq, Eq)]
    pub(super) enum Refusal {
        Counts(u32, u32, u32),
        Unreadable(usize),
        NullPreset(usize),
        BaseHash(&'static str),
        Source(u32),
    }

    fn entries(mem: &impl Mem, print: &Print) -> Result<Vec<Entry>, Refusal> {
        let mut bytes = vec![0u8; print.count as usize * ENTRY];
        if print.table == 0 || !mem.read(print.table, &mut bytes) {
            return Err(Refusal::Unreadable(print.table));
        }
        let word = |e: &[u8], at: usize| u64::from_le_bytes(e[at..at + 8].try_into().unwrap_or_default()) as usize;
        let out: Vec<Entry> = bytes
            .chunks_exact(ENTRY)
            .map(|e| Entry { hash: u32::from_le_bytes(e[..4].try_into().unwrap_or_default()), preset: word(e, PRESET), info: word(e, INFO) })
            .collect();
        match out.iter().position(|e| e.preset == 0) {
            Some(i) => Err(Refusal::NullPreset(i)),
            None => Ok(out),
        }
    }

    /// The base type of a name, where its hash and its preset's are the name's.
    fn base_of(mem: &impl Mem, types: &[Entry], name: &'static str) -> Result<usize, Refusal> {
        let h = hash(name);
        let i = types[..BASE_TYPES].iter().position(|e| e.hash == h).ok_or(Refusal::BaseHash(name))?;
        match u32_at(mem, types[i].preset) {
            Some(p) if p == h => Ok(i),
            Some(_) => Err(Refusal::BaseHash(name)),
            None => Err(Refusal::Unreadable(types[i].preset)),
        }
    }

    /// The changes `mode` asks of the table, or why none.
    pub(super) fn plan(mem: &impl Mem, print: &Print, mode: Mode) -> Result<Vec<Change>, Refusal> {
        if (print.count, print.preset_count, print.info_count) != (TYPES, PRESETS, INFOS) {
            return Err(Refusal::Counts(print.count, print.preset_count, print.info_count));
        }
        let types = entries(mem, print)?;
        for name in SENTINELS {
            base_of(mem, &types, name)?;
        }
        let mut sources = Vec::new();
        for (name, base) in RAIN {
            let source = match mode {
                Mode::Off => return Ok(Vec::new()),
                Mode::Base => types[base_of(mem, &types, base)?].preset,
                Mode::Type(n) => types.get(n as usize).ok_or(Refusal::Source(n))?.preset,
            };
            sources.push((hash(name), source));
        }
        // A type's name: its info's hash, or its own where it has no info (a base type).
        let mut names = Vec::with_capacity(types.len());
        for e in &types {
            names.push(if e.info == 0 { e.hash } else { u32_at(mem, e.info).ok_or(Refusal::Unreadable(e.info))? });
        }
        let rainy = |h: u32| RAIN.iter().any(|(n, _)| hash(n) == h);
        // The skies a type without rain draws: a rain type on one of them is the fault; one with a sky of its own (the mission's) rains already.
        let plain: Vec<usize> = types.iter().zip(&names).filter(|&(_, &h)| !rainy(h)).map(|(e, _)| e.preset).collect();
        let mut changes = Vec::new();
        for (index, e) in types.iter().enumerate().skip(BASE_TYPES) {
            if e.info == 0 || !plain.contains(&e.preset) {
                continue;
            }
            if let Some(&(_, ours)) = sources.iter().find(|&&(h, _)| h == names[index])
                && ours != e.preset
            {
                changes.push(Change { index, original: e.preset, ours });
            }
        }
        Ok(changes)
    }

    /// Writes the changes; those written.
    pub(super) fn apply(mem: &mut impl Mem, print: &Print, changes: &[Change]) -> Vec<Change> {
        changes.iter().copied().filter(|c| mem.write_ptr(print.table + c.index * ENTRY + PRESET, c.ours)).collect()
    }

    /// The title's own memory: read through `ReadProcessMemory`, which fails instead of faulting where memory went away.
    struct Title;

    impl Mem for Title {
        fn read(&self, at: usize, out: &mut [u8]) -> bool {
            use windows_sys::Win32::System::Diagnostics::Debug::ReadProcessMemory;
            use windows_sys::Win32::System::Threading::GetCurrentProcess;
            let mut got = 0usize;
            // SAFETY: `out` is writable for its length; the call checks the source.
            let ok = unsafe { ReadProcessMemory(GetCurrentProcess(), at as *const _, out.as_mut_ptr().cast(), out.len(), &mut got) };
            ok != 0 && got == out.len()
        }

        fn write_ptr(&mut self, at: usize, value: usize) -> bool {
            if !writable(at) {
                tracing::warn!("weather rain sky: {at:#x} is not writable; left as it is");
                return false;
            }
            // SAFETY: an entry's preset pointer of a table `plan` read and checked, committed read-write memory, 8 aligned bytes: one store.
            unsafe { std::ptr::write_volatile(at as *mut usize, value) };
            true
        }
    }

    /// Whether 8 bytes at `at` are aligned and in committed read-write memory.
    fn writable(at: usize) -> bool {
        use windows_sys::Win32::System::Memory::{MEM_COMMIT, MEMORY_BASIC_INFORMATION, PAGE_EXECUTE_READWRITE, PAGE_READWRITE, VirtualQuery};
        if !at.is_multiple_of(8) {
            return false;
        }
        // SAFETY: plain data, filled by the call.
        let mut info: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
        // SAFETY: a query into a struct of its size.
        let got = unsafe { VirtualQuery(at as *const _, &mut info, size_of_val(&info)) };
        got != 0 && info.State == MEM_COMMIT && matches!(info.Protect, PAGE_READWRITE | PAGE_EXECUTE_READWRITE) && at + 8 <= info.BaseAddress as usize + info.RegionSize
    }

    struct State {
        /// The table's print when it was changed, and the changes.
        done: Option<(Print, Vec<Change>)>,
        /// The last frame's print: a table that holds for two frames is no table being built.
        last: Option<Print>,
        checked: Option<Instant>,
        /// A print that was refused (said once).
        refused: Option<Print>,
        /// Since when a change waits for its type to leave the weather shown.
        held: Option<Instant>,
    }

    static STATE: Mutex<State> = Mutex::new(State { done: None, last: None, checked: None, refused: None, held: None });
    static MODE: Mutex<Mode> = Mutex::new(Mode::Off);
    static BASE: AtomicUsize = AtomicUsize::new(0);

    /// # Safety
    /// The program of this build at `base`.
    unsafe fn read<T: Copy>(base: usize, rva: usize) -> T {
        // SAFETY: by contract: the manager's globals in the title's data.
        unsafe { ((base + rva) as *const T).read_volatile() }
    }

    /// # Safety
    /// As [`read`].
    unsafe fn print(base: usize) -> Print {
        // SAFETY: by contract.
        unsafe {
            Print {
                table: read(base, TYPES_AT),
                count: read(base, TYPE_COUNT),
                preset_count: read(base, PRESET_COUNT),
                info_count: read(base, INFO_COUNT),
            }
        }
    }

    /// `f` under the script mutex every weather command takes.
    ///
    /// # Safety
    /// As [`read`]; the lock and unlock were checked.
    unsafe fn locked(base: usize, f: impl FnOnce()) {
        // SAFETY: by contract: the title's functions of this build, `fn(mutex)`.
        unsafe {
            let lock: unsafe extern "system" fn(usize) = std::mem::transmute(base + SCRIPT_LOCK.0);
            let unlock: unsafe extern "system" fn(usize) = std::mem::transmute(base + SCRIPT_UNLOCK.0);
            lock(base + SCRIPT_MUTEX);
            f();
            unlock(base + SCRIPT_MUTEX);
        }
    }

    /// Before the frame's weather update, on the title's thread.
    unsafe extern "C" fn before_update(_: *mut Regs) {
        let base = BASE.load(Acquire);
        let mode = *MODE.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if base != 0 && mode != Mode::Off {
            // SAFETY: `install` checked the build and the script lock; the title's thread before its weather update.
            let _ = std::panic::catch_unwind(|| unsafe { step(base, mode) });
        }
    }

    /// # Safety
    /// As [`locked`]; on the title's thread before its weather update.
    unsafe fn step(base: usize, mode: Mode) {
        let Ok(mut guard) = STATE.try_lock() else { return };
        let state = &mut *guard;
        // SAFETY: by contract.
        let now = unsafe { print(base) };
        if now.table == 0 || now.count == 0 {
            state.last = Some(now);
            return;
        }
        let mut mem = Title;
        if let Some((was, changes)) = &state.done {
            if *was != now {
                tracing::info!("weather rain sky: the type table was loaded anew; changing it again");
                state.done = None;
            } else {
                if state.checked.is_some_and(|t| t.elapsed() < CHECK_EVERY) {
                    return;
                }
                state.checked = Some(Instant::now());
                if usize_at(&mem, now.table + changes[0].index * ENTRY + PRESET) == Some(changes[0].ours) {
                    return;
                }
                tracing::info!("weather rain sky: the type table was written anew in place; changing it again");
                state.done = None;
            }
        }
        let steady = state.last == Some(now);
        state.last = Some(now);
        if !steady || state.refused == Some(now) && state.checked.is_some_and(|t| t.elapsed() < CHECK_EVERY) {
            return;
        }
        state.checked = Some(Instant::now());
        match plan(&mem, &now, mode) {
            Ok(changes) if changes.is_empty() => {
                if state.refused.replace(now) != Some(now) {
                    tracing::info!("weather rain sky: nothing to change ({mode:?})");
                }
            }
            Ok(changes) => {
                // SAFETY: by contract: the manager's globals.
                let shown = SHOWN.map(|at| i64::from(unsafe { read::<i32>(base, at) }));
                // A sky changed under the weather shown cuts at once: wait for it to go, up to two minutes.
                let in_use = changes.iter().any(|c| shown.contains(&(c.index as i64)));
                if in_use {
                    let since = *state.held.get_or_insert_with(Instant::now);
                    if since.elapsed() < HOLD_AT_MOST {
                        state.refused = Some(now);
                        return;
                    }
                }
                state.held = None;
                let mut written = Vec::new();
                // SAFETY: by contract.
                unsafe { locked(base, || written = apply(&mut mem, &now, &changes)) };
                if written.is_empty() {
                    state.refused = Some(now);
                    return;
                }
                tracing::info!("weather rain sky: {} rain types draw a sky with rain ({mode:?})", written.len());
                state.done = Some((now, written));
                state.checked = Some(Instant::now());
            }
            Err(why) => {
                if state.refused.replace(now) != Some(now) {
                    tracing::warn!("weather rain sky: not this build's table, nothing changed: {why:?}");
                }
            }
        }
    }

    /// # Safety
    /// See [`super::super::install`].
    pub(super) unsafe fn install(base: usize, mode: Mode) {
        // SAFETY: by contract: the title's code.
        if !unsafe { is(base, SCRIPT_LOCK) && is(base, SCRIPT_UNLOCK) } {
            tracing::warn!("weather rain sky (LARP_WEATHER_RAIN_SKY): the script lock is other code; off");
            return;
        }
        *MODE.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = mode;
        BASE.store(base, Release);
        // SAFETY: by contract; the call's bytes and target are checked first.
        match unsafe { callhook::redirect_call(base + UPDATE_CALL, base + UPDATE, before_update) } {
            Ok(()) => tracing::info!("weather rain sky (LARP_WEATHER_RAIN_SKY): {mode:?}, once the type table is there"),
            Err(e) => {
                BASE.store(0, Release);
                tracing::warn!("weather rain sky (LARP_WEATHER_RAIN_SKY) at +{UPDATE_CALL:#x}: {e}; off");
            }
        }
    }

    #[cfg(test)]
    mod tests {
        use std::collections::BTreeMap;

        use super::*;

        /// A made-up title: a type table, presets and infos.
        struct Fake(BTreeMap<usize, u8>);

        impl Fake {
            fn put(&mut self, at: usize, data: &[u8]) {
                for (i, b) in data.iter().enumerate() {
                    self.0.insert(at + i, *b);
                }
            }
        }

        impl Mem for Fake {
            fn read(&self, at: usize, out: &mut [u8]) -> bool {
                out.iter_mut().enumerate().all(|(i, o)| self.0.get(&(at + i)).map(|b| *o = *b).is_some())
            }
            fn write_ptr(&mut self, at: usize, value: usize) -> bool {
                self.put(at, &(value as u64).to_le_bytes());
                true
            }
        }

        const TABLE: usize = 0x10_0000;
        const BASE_NAMES: [&str; 16] =
            ["HIGHPRESSURE", "SUNNY", "B2", "B3", "CLOUDS", "OVERCAST", "B6", "DRIZZLE", "RAIN", "THUNDER", "THUNDERSTORM", "HURRICANE", "SHOWER", "B13", "B14", "B15"];

        /// 168 types: the base with their own presets; 60 (drizzle) and 61 (shower) on a sparse preset, 36 (rain) on a dense one.
        fn fake() -> (Fake, Print) {
            let mut f = Fake(BTreeMap::new());
            let preset = |k: usize| 0x20_0000 + k * 0x200;
            let info = |k: usize| 0x30_0000 + k * 0x40;
            for (k, n) in BASE_NAMES.iter().enumerate() {
                f.put(preset(k), &hash(n).to_le_bytes());
            }
            f.put(preset(16), &0x6c98_f28eu32.to_le_bytes());
            f.put(preset(17), &0xd117_1f87u32.to_le_bytes());
            for (k, n) in ["SUNNY", "DRIZZLE", "SHOWER", "RAIN", "HURRICANE", "CLOUDS"].iter().enumerate() {
                f.put(info(k), &hash(n).to_le_bytes());
            }
            for i in 0..TYPES as usize {
                let (h, p, inf) = if i < 16 {
                    (hash(BASE_NAMES[i]), preset(i), 0)
                } else {
                    let (p, inf) = match i {
                        60 => (preset(16), info(1)),
                        61 => (preset(16), info(2)),
                        36 => (preset(17), info(3)),
                        45 => (preset(11), info(4)),
                        58 => (preset(5), info(5)),
                        _ => (preset(16), info(0)),
                    };
                    (0x1000_0000 + i as u32, p, inf)
                };
                let mut e = [0u8; ENTRY];
                e[..4].copy_from_slice(&h.to_le_bytes());
                e[PRESET..PRESET + 8].copy_from_slice(&(p as u64).to_le_bytes());
                e[INFO..INFO + 8].copy_from_slice(&(inf as u64).to_le_bytes());
                f.put(TABLE + i * ENTRY, &e);
            }
            (f, Print { table: TABLE, count: TYPES, preset_count: PRESETS, info_count: INFOS })
        }

        fn preset_of(f: &Fake, i: usize) -> usize {
            usize_at(f, TABLE + i * ENTRY + PRESET).unwrap()
        }

        #[test]
        fn names_hash_as_the_title_hashes_them() {
            assert_eq!([hash("DRIZZLE"), hash("SHOWER"), hash("SUNNY"), hash("OVERCAST")], [0x995c_7f44, 0xe726_79d5, 0x614a_1f91, 0xbb89_8d2d]);
        }

        #[test]
        fn the_switch_reads_one_a_type_or_nothing() {
            assert_eq!([mode(Some("1")), mode(Some(" 36 ")), mode(Some("0")), mode(Some("168")), mode(Some("x")), mode(None)], [
                Mode::Base,
                Mode::Type(36),
                Mode::Off,
                Mode::Off,
                Mode::Off,
                Mode::Off
            ]);
        }

        #[test]
        fn only_the_seasons_rain_types_change() {
            let (mut f, p) = fake();
            let before: Vec<usize> = (0..TYPES as usize).map(|i| preset_of(&f, i)).collect();
            let changes = plan(&f, &p, Mode::Base).unwrap();
            apply(&mut f, &p, &changes);
            let changed: Vec<usize> = changes.iter().map(|c| c.index).collect();
            assert_eq!(changed, [60, 61], "36 draws a sky of its own");
            assert_eq!((preset_of(&f, 60), preset_of(&f, 61)), (before[7], before[12]));
            for i in (0..TYPES as usize).filter(|i| !changed.contains(i)) {
                assert_eq!(preset_of(&f, i), before[i], "type {i}");
            }
            assert!(plan(&f, &p, Mode::Base).unwrap().is_empty(), "once is enough");
        }

        #[test]
        fn a_type_number_gives_its_preset_to_every_rain_type() {
            let (mut f, p) = fake();
            let dense = preset_of(&f, 36);
            let changes = plan(&f, &p, Mode::Type(36)).unwrap();
            apply(&mut f, &p, &changes);
            assert_eq!((preset_of(&f, 60), preset_of(&f, 61)), (dense, dense));
        }

        #[test]
        fn another_build_is_left_alone() {
            let (f, mut p) = fake();
            p.count = 167;
            assert!(matches!(plan(&f, &p, Mode::Base), Err(Refusal::Counts(..))));
            let (mut f, p) = fake();
            f.put(0x20_0000 + 7 * 0x200, &0u32.to_le_bytes());
            assert_eq!(plan(&f, &p, Mode::Base), Err(Refusal::BaseHash("DRIZZLE")));
            let (mut f, p) = fake();
            f.put(TABLE + 70 * ENTRY + PRESET, &0u64.to_le_bytes());
            assert_eq!(plan(&f, &p, Mode::Base), Err(Refusal::NullPreset(70)));
            let (mut f, p) = fake();
            f.0.remove(&(TABLE + 100 * ENTRY));
            assert_eq!(plan(&f, &p, Mode::Base), Err(Refusal::Unreadable(TABLE)));
        }
    }
}

pub(super) mod cover {
    use std::cell::UnsafeCell;
    use std::sync::atomic::AtomicU32;

    use super::*;

    /// The block's length and `K`'s place in it.
    const LEN: usize = 0xd60;
    const K_AT: usize = 0x82c;
    const EXP_MIN: f32 = 0.25;
    const EXP_MAX: f32 = 1.0;
    const EXP_USUAL: f32 = 0.5;
    /// The block in the title's data.
    const BLOCK: usize = 0x0849_2070;
    /// The function that stores `K` in the block and sends it, its store (`... vmovss [block+0x82c], xmm0`) and its send (`lea r8, [rbp+0xf90]`
    /// through the call of the upload, which fills the source at `r8`: `[r8] = 1` (the processor's memory), `[r8+8]` the block, `[r8+0x10]`
    /// its length).
    const OWNER: (usize, &[u8]) =
        (0x0545_bfa0, &[0x55, 0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x53, 0xb8, 0x18, 0x11, 0x00, 0x00, 0xe8, 0x8a, 0xb1, 0x1e, 0x00, 0x48, 0x29, 0xc4]);
    const STORE: (usize, &[u8]) = (0x0545_d62f, &[
        0x48, 0x8d, 0x05, 0xda, 0xbe, 0x6e, 0x05, 0x48, 0x0f, 0x44, 0xc8, 0x49, 0x8b, 0x87, 0x50, 0x04, 0x03, 0x00, 0xc5, 0xfa, 0x10, 0x01, 0xc5, 0xfa, 0x11, 0x05, 0x4f,
        0x52, 0x03, 0x03,
    ]);
    const SEND: (usize, &[u8]) = (0x0545_f608, &[
        0x4c, 0x8d, 0x85, 0x90, 0x0f, 0x00, 0x00, 0x48, 0x8d, 0x05, 0x5a, 0x2a, 0x03, 0x03, 0xc5, 0xc8, 0x57, 0xf6, 0x48, 0x8d, 0x95, 0xe0, 0x0d, 0x00, 0x00, 0x4c, 0x8d,
        0x0d, 0xa8, 0x37, 0x03, 0x03, 0xc6, 0x81, 0xa4, 0x21, 0x01, 0x00, 0x01, 0x41, 0xc7, 0x00, 0x01, 0x00, 0x00, 0x00, 0x49, 0x89, 0x40, 0x08, 0x31, 0xc0, 0x49, 0xc7,
        0x40, 0x10, 0x60, 0x0d, 0x00, 0x00, 0xc7, 0x02, 0x00, 0x00, 0x00, 0x00, 0x4c, 0x89, 0x4a, 0x08, 0x48, 0x89, 0x42, 0x10, 0xc5, 0xf8, 0x11, 0x72, 0x20, 0xc5, 0xf8,
        0x11, 0x72, 0x2c, 0x49, 0x89, 0x40, 0x18, 0x48, 0xc7, 0x42, 0x18, 0xff, 0xff, 0xff, 0xff, 0x48, 0x83, 0xec, 0x20, 0xe8, 0x8f, 0xdd, 0xe7, 0xff,
    ]);
    /// The send's call (the last five bytes of the send), and the upload it calls (`add rcx, 0x12780; jmp copy`), and the copy, which takes its
    /// source before it returns.
    const UPLOAD_CALL: usize = 0x0545_f66c;
    const UPLOAD: (usize, &[u8]) = (0x052d_d400, &[0x48, 0x81, 0xc1, 0x80, 0x27, 0x01, 0x00, 0xe9, 0x04, 0x6e, 0x21, 0xfb]);
    const COPY: (usize, &[u8]) = (0x004f_4210, &[
        0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53, 0x48, 0x81, 0xec, 0x88, 0x01, 0x00, 0x00, 0xc5, 0xf9, 0x7f, 0xbc, 0x24, 0x70, 0x01, 0x00,
        0x00, 0xc5, 0xf9, 0x7f, 0xb4, 0x24, 0x60, 0x01, 0x00, 0x00, 0x48, 0x8b, 0x41, 0x48, 0x4c, 0x89, 0xc3, 0x48, 0x89, 0xd7,
    ]);

    static BASE: AtomicUsize = AtomicUsize::new(0);
    static EXP: AtomicU32 = AtomicU32::new(0);
    static REFUSED: AtomicBool = AtomicBool::new(false);
    static SEEN: AtomicBool = AtomicBool::new(false);

    #[repr(C, align(16))]
    struct Block(UnsafeCell<[u8; LEN]>);

    thread_local! {
        /// The block as sent; per thread, so two sends never share it.
        static OURS: Block = const { Block(UnsafeCell::new([0; LEN])) };
    }

    /// `LARP_WEATHER_RAIN_LINEAR_EXP`: inside [0.25, 1), else the usual one (`Err` with the value refused).
    pub(super) fn exponent(value: Option<&str>) -> Result<f32, String> {
        let Some(v) = value else { return Ok(EXP_USUAL) };
        v.trim().parse::<f32>().ok().filter(|e| (EXP_MIN..EXP_MAX).contains(e)).ok_or_else(|| v.to_owned())
    }

    /// The `K` sent: `k^exp` inside (0, 1), the title's own otherwise (0, 1, out of range, not a number).
    pub(super) fn curve(k: f32, exp: f32) -> f32 {
        if k > 0.0 && k < 1.0 { k.powf(exp) } else { k }
    }

    /// `ours` from `block` with its `K` curved; whether it is to be sent (the title's goes where `K` stays).
    fn rewritten(block: &[u8; LEN], ours: &mut [u8; LEN], exp: f32) -> Option<(f32, f32)> {
        let k = f32::from_le_bytes(block[K_AT..K_AT + 4].try_into().ok()?);
        let sent = curve(k, exp);
        if sent.to_bits() == k.to_bits() {
            return None;
        }
        ours.copy_from_slice(block);
        ours[K_AT..K_AT + 4].copy_from_slice(&sent.to_le_bytes());
        Some((k, sent))
    }

    /// Before the upload: if this is the block's send as checked, it takes our copy with the curved `K`.
    unsafe extern "C" fn before_upload(regs: *mut Regs) {
        let base = BASE.load(Acquire);
        if base == 0 {
            return;
        }
        // SAFETY: the thunk's saved registers; at the checked site `r8` is the title's source on its stack (`lea r8, [rbp+0xf90]`), filled by the
        // checked bytes just before the call.
        let src = unsafe { (*regs).r8 } as usize;
        // SAFETY: as above.
        let (kind, from, len) = unsafe { ((src as *const u32).read_unaligned(), ((src + 8) as *const usize).read_unaligned(), ((src + 0x10) as *const usize).read_unaligned()) };
        let block = base + BLOCK;
        if kind != 1 || from != block || len != LEN {
            if !REFUSED.swap(true, Relaxed) {
                tracing::warn!(kind, len, "weather rain linear: a send at the site is not the block's: left alone (once)");
            }
            return;
        }
        let exp = f32::from_bits(EXP.load(Relaxed));
        // SAFETY: the title's block of `LEN` bytes in its data, just compared with the source.
        let title = unsafe { &*(block as *const [u8; LEN]) };
        let sent = OURS.with(|ours| {
            // SAFETY: this thread's copy, which nothing else touches; nothing in this call comes back here.
            let buf = unsafe { &mut *ours.0.get() };
            let sent = rewritten(title, buf, exp);
            if sent.is_some() {
                // SAFETY: the source read above; the upload copies from it before it returns, and the title writes the slot again before
                // anything reads it.
                unsafe { ((src + 8) as *mut usize).write_unaligned(buf.as_ptr() as usize) };
            }
            sent
        });
        if !SEEN.swap(true, Relaxed) {
            tracing::info!("weather rain linear: the first send seen (K, sent: {sent:?})");
        }
    }

    /// # Safety
    /// See [`super::super::install`].
    pub(super) unsafe fn install(base: usize, exp: Option<&str>) {
        let exp = exponent(exp).unwrap_or_else(|v| {
            tracing::warn!("weather rain linear: LARP_WEATHER_RAIN_LINEAR_EXP={v:?} is no number in [{EXP_MIN}, {EXP_MAX}): {EXP_USUAL}");
            EXP_USUAL
        });
        // SAFETY: by contract: the title's code.
        if let Some(&(rva, _)) = [SEND, UPLOAD, COPY, STORE, OWNER].iter().find(|&&code| !unsafe { is(base, code) }) {
            tracing::warn!("weather rain linear (LARP_WEATHER_RAIN_LINEAR): +{rva:#x} is other code; off");
            return;
        }
        EXP.store(exp.to_bits(), Relaxed);
        BASE.store(base, Release);
        // SAFETY: by contract; the call's bytes and target are checked first.
        match unsafe { callhook::redirect_call(base + UPLOAD_CALL, base + UPLOAD.0, before_upload) } {
            Ok(()) => tracing::info!("weather rain linear (LARP_WEATHER_RAIN_LINEAR): the rain map's coverage K sent as K^{exp}"),
            Err(e) => {
                BASE.store(0, Release);
                tracing::warn!("weather rain linear at +{UPLOAD_CALL:#x}: {e}; off");
            }
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn the_curve_leaves_the_ends_alone() {
            assert!(K_AT + 4 <= LEN);
            assert_eq!([curve(0.0, 0.5), curve(1.0, 0.5), curve(-0.2, 0.5), curve(1.5, 0.5)], [0.0, 1.0, -0.2, 1.5]);
            assert!(curve(f32::NAN, 0.5).is_nan());
            assert!((curve(0.6, 0.5) - 0.7746).abs() < 1e-3);
            // The term the map takes, at the seasons' downpour: 0.2 before, 0.55 after.
            assert!((2.0 * curve(0.6, 0.5) - 1.0 - 0.549).abs() < 1e-2);
        }

        #[test]
        fn the_exponent_is_kept_in_its_range() {
            assert_eq!(exponent(None), Ok(0.5));
            assert_eq!(exponent(Some(" 0.25 ")), Ok(0.25));
            assert_eq!(exponent(Some("1")), Err("1".into()));
            assert_eq!(exponent(Some("0.1")), Err("0.1".into()));
            assert_eq!(exponent(Some("x")), Err("x".into()));
        }

        #[test]
        fn only_a_changed_k_sends_our_copy() {
            let mut block = [7u8; LEN];
            let mut ours = [0u8; LEN];
            block[K_AT..K_AT + 4].copy_from_slice(&1.0f32.to_le_bytes());
            assert_eq!(rewritten(&block, &mut ours, 0.5), None, "1 stays: the title's block goes");
            block[K_AT..K_AT + 4].copy_from_slice(&0.36f32.to_le_bytes());
            let (k, sent) = rewritten(&block, &mut ours, 0.5).unwrap();
            assert_eq!(k, 0.36);
            assert!((sent - 0.6).abs() < 1e-6);
            assert_eq!(f32::from_le_bytes(ours[K_AT..K_AT + 4].try_into().unwrap()), sent);
            assert!(ours[..K_AT].iter().chain(&ours[K_AT + 4..]).all(|&b| b == 7), "the rest as the title's");
            assert_eq!(f32::from_le_bytes(block[K_AT..K_AT + 4].try_into().unwrap()), 0.36, "the title's block is not written");
        }
    }
}
