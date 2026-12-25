//! The PS5 build's haptic feel (`LARP_DS_PS5_FEEL`: `auto`, the default, only with a PlayStation pad there at the start; `1` always; `0`
//! never): the gain the PS5 mixes `PadHaptics` at, the PS5's engine haptics settings per vehicle class, and the PS5's pad-shake motor
//! levels. Every site is compared with the bytes it replaces first (a site that differs is left alone, and the log says which went in); the
//! hooks act as on the PS5 only while a PlayStation pad is open, and as the stock code otherwise (the shake sites through trampolines of
//! their displaced prologues).
//!
//! From larpcity/larp (`gameinput/feel.rs`, after larp-more-better 0.8.1 82a3657af3, GPL-3.0); the title offsets are those of the haptics
//! mixer's build ([`crate::haptics`]).

use std::sync::atomic::{AtomicUsize, Ordering};

const GAIN_NAME: usize = 0x5ad_0dd4;
const XBOX_GAIN: [u8; 5] = [0xba, 0x1b, 0x18, 0x13, 0xf6];
const PS5_GAIN: [u8; 5] = [0xba, 0x79, 0xf1, 0x2a, 0xe4];

const LOOKUP: usize = 0x83_ca10;
const LOOKUP_ENTRY: [u8; 7] = [0xff, 0xc9, 0x83, 0xf9, 0x04, 0x77, 0x1b];
const FIND: usize = 0x83_ca40;
const CLASSES: u32 = 0x17;
const XBOX_KEYS: [u32; 5] = [0x4e02_24c1, 0xe585_9c7d, 0x27f0_c939, 0x4e02_24c1, 0xfcd1_a8e2];
const PS5_KEYS: [u32; 5] = [0xb021_20b1, 0x95e6_2057, 0x9fee_c5bd, 0, 0x8097_c4c8];

const SHAKE: usize = 0x112_d920;
const SHAKE_ENTRY: [u8; 12] = [0x48, 0x83, 0xec, 0x38, 0xc5, 0xf2, 0x59, 0x05, 0x64, 0xa8, 0x71, 0x05];
const TRACKS: usize = 0x223_4860;
const TRACKS_ENTRY: [u8; 12] = [0x48, 0x83, 0xec, 0x38, 0xc5, 0xf2, 0x59, 0x05, 0x24, 0x39, 0x61, 0x04];
/// Both prologues end with `vmulss xmm0, xmm1, [rip+disp32]`: the displacement's place.
const SHAKE_RIP: [usize; 1] = [8];
const SUBMIT: usize = 0x112_d9d0;
const SHAKE_MANAGER: usize = 0xab7_78d0;

static BASE: AtomicUsize = AtomicUsize::new(0);
static STOCK_SHAKE: AtomicUsize = AtomicUsize::new(0);
static STOCK_TRACKS: AtomicUsize = AtomicUsize::new(0);

fn choice(raw: &str) -> &'static str {
    match raw.trim().to_ascii_lowercase().as_str() {
        "1" | "on" | "true" | "yes" => "on",
        "0" | "off" | "false" | "no" => "off",
        _ => "auto",
    }
}

fn wanted(raw: Option<&str>, playstation_present: impl FnOnce() -> bool) -> bool {
    match raw.map(choice) {
        Some("on") => true,
        Some("off") => false,
        _ => playstation_present(),
    }
}

fn vehicle_class(class: u32) -> Option<usize> {
    class.checked_sub(1).filter(|&i| i <= 4 && CLASSES & (1 << i) != 0).map(|i| i as usize)
}

fn engine_keys(index: usize, playstation: bool) -> impl Iterator<Item = u32> {
    let ps5 = playstation.then_some(PS5_KEYS[index]).filter(|&key| key != 0);
    ps5.into_iter().chain([XBOX_KEYS[index]])
}

fn ps5_shake(v: f32) -> (i32, i32) {
    let level = if v.is_nan() || v <= 0.0 { 0 } else { v.min(1.0).mul_add(254.0, 1.0) as i32 };
    (level, level)
}

fn playstation_open() -> bool {
    crate::playstation::connected_now()
}

extern "system" fn engine_lookup(class: u32) -> usize {
    let Some(index) = vehicle_class(class) else {
        return 0;
    };
    let base = BASE.load(Ordering::Acquire);
    // SAFETY: the title's lookup by key, of the build whose entry was compared.
    let find: extern "system" fn(u32) -> usize = unsafe { std::mem::transmute(base + FIND) };
    let mut last = 0;
    for key in engine_keys(index, playstation_open()) {
        last = find(key);
        if last != 0 {
            break;
        }
    }
    last
}

fn submit(duration: i32, (heavy, light): (i32, i32), delay: i32) -> usize {
    let base = BASE.load(Ordering::Acquire);
    // SAFETY: the title's shake submission, as its stock shake calls it.
    let submit: extern "system" fn(usize, i32, i32, i32, i32, i32) -> usize = unsafe { std::mem::transmute(base + SUBMIT) };
    submit(base + SHAKE_MANAGER, duration, heavy, duration, light, delay)
}

extern "system" fn shake(duration: i32, intensity: f32, delay: i32) -> usize {
    if playstation_open() {
        return submit(duration, ps5_shake(intensity), delay);
    }
    // SAFETY: published before SHAKE was redirected, with the title's calling convention.
    let stock: extern "system" fn(i32, f32, i32) -> usize = unsafe { std::mem::transmute(STOCK_SHAKE.load(Ordering::Acquire)) };
    stock(duration, intensity, delay)
}

extern "system" fn tracks(duration: i32, intensity: f32) -> usize {
    if playstation_open() {
        return 0;
    }
    // SAFETY: as above.
    let stock: extern "system" fn(i32, f32) -> usize = unsafe { std::mem::transmute(STOCK_TRACKS.load(Ordering::Acquire)) };
    stock(duration, intensity)
}

/// Which sites went in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Placed {
    gain: bool,
    engine: bool,
    shake: bool,
}

/// Places the PS5 feel in the title image of `size` bytes at `base`, as `LARP_DS_PS5_FEEL` asks.
///
/// # Safety
/// The image is mapped and none of its code runs yet.
pub(crate) unsafe fn install(base: usize, size: usize) {
    if !wanted(std::env::var("LARP_DS_PS5_FEEL").ok().as_deref(), crate::playstation::present) {
        return;
    }
    // SAFETY: the caller's promise.
    let placed = unsafe { place(base, size) };
    tracing::info!(
        gain = placed.gain,
        engine = placed.engine,
        shake = placed.shake,
        "input: the PS5's haptic feel while a PlayStation pad is open (LARP_DS_PS5_FEEL)"
    );
}

/// # Safety
/// As [`install`].
unsafe fn place(base: usize, size: usize) -> Placed {
    let fits = |at: usize, len: usize| at + len <= size;
    BASE.store(base, Ordering::Release);
    let mut placed = Placed::default();
    if fits(GAIN_NAME, XBOX_GAIN.len()) {
        // SAFETY: title code compared by `patch` first; nothing runs yet.
        placed.gain = unsafe { csr_loader::patch(base + GAIN_NAME, &XBOX_GAIN, &PS5_GAIN) }.is_ok();
    }
    if fits(LOOKUP, LOOKUP_ENTRY.len()) {
        let ours = engine_lookup as extern "system" fn(u32) -> usize as usize;
        // SAFETY: as above; ours does all the lookup did, with the PS5's keys first.
        placed.engine = unsafe { csr_loader::replace(base + LOOKUP, &LOOKUP_ENTRY, ours) }.is_ok();
    }
    if fits(SHAKE, SHAKE_ENTRY.len()) && fits(TRACKS, TRACKS_ENTRY.len()) {
        let at = |rva: usize| unsafe { std::slice::from_raw_parts((base + rva) as *const u8, 12) };
        // (Both or neither: half of the PS5's shake would be neither feel.)
        if at(SHAKE) == SHAKE_ENTRY && at(TRACKS) == TRACKS_ENTRY {
            let shake = shake as extern "system" fn(i32, f32, i32) -> usize as usize;
            let tracks = tracks as extern "system" fn(i32, f32) -> usize as usize;
            // SAFETY: whole instructions compared by `detour`, the one RIP-relative operand named; ours have their signatures.
            placed.shake = unsafe {
                csr_loader::detour(base + SHAKE, &SHAKE_ENTRY, &SHAKE_RIP, shake, &STOCK_SHAKE).is_ok()
                    && csr_loader::detour(base + TRACKS, &TRACKS_ENTRY, &SHAKE_RIP, tracks, &STOCK_TRACKS).is_ok()
            };
        }
    }
    placed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn playstation_shake_clamps_and_zero_stops_both_motors() {
        assert_eq!(ps5_shake(0.02), (6, 6));
        assert_eq!(ps5_shake(0.5), (128, 128));
        assert_eq!(ps5_shake(2.0), (255, 255));
        assert_eq!(ps5_shake(0.0), (0, 0));
        assert_eq!(ps5_shake(-1.0), (0, 0));
        assert_eq!(ps5_shake(f32::NAN), (0, 0));
    }

    #[test]
    fn engine_keys_prefer_the_ps5_settings_only_with_a_playstation_pad() {
        assert_eq!(vehicle_class(0), None);
        assert_eq!(vehicle_class(4), None);
        assert_eq!(vehicle_class(6), None);
        assert_eq!(vehicle_class(1), Some(0));
        assert_eq!(vehicle_class(5), Some(4));
        assert_eq!(engine_keys(0, true).collect::<Vec<_>>(), [0xb021_20b1, 0x4e02_24c1]);
        assert_eq!(engine_keys(0, false).collect::<Vec<_>>(), [0x4e02_24c1]);
        assert_eq!(engine_keys(3, true).collect::<Vec<_>>(), [0x4e02_24c1]);
    }

    #[test]
    fn auto_asks_for_a_playstation_pad_and_the_others_do_not() {
        for raw in [None, Some("auto"), Some(" AUTO ")] {
            assert!(wanted(raw, || true));
            assert!(!wanted(raw, || false));
        }
        for raw in ["1", " on ", "TRUE"] {
            assert!(wanted(Some(raw), || panic!("on asks for no pad")));
        }
        for raw in ["0", " off ", "FALSE", "no"] {
            assert!(!wanted(Some(raw), || panic!("off asks for no pad")));
        }
    }

    #[test]
    fn nothing_is_placed_in_an_image_with_other_code() {
        let mut image = vec![0x90u8; TRACKS + 0x100];
        // SAFETY: our own buffer; no code of it runs.
        let placed = unsafe { place(image.as_mut_ptr() as usize, image.len()) };
        assert_eq!(placed, Placed::default());
        assert!(image.iter().all(|&b| b == 0x90));
    }
}
