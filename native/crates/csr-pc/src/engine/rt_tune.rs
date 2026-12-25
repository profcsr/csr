//! The title's ray-traced reflections, global illumination and local shadows tuned through its own quality values (no program of the title's or
//! ours changes): `LARP_RT_ULTRA` and `LARP_RT_EXPERIMENTAL`, both off unless asked; with neither nothing is read or written.
//!
//! - `LARP_RT_ULTRA=crisp|max|raw|auto` (`auto` is `crisp`): a live denoiser preset, written before every frame the engine begins (where the
//!   title has set its own since, ours again): the reflections' denoiser passes, their blend, ramp and trace distance, the GI's screen probes'
//!   and radiance cache's history and rate, the local shadows' blend. `crisp` two reflection denoiser passes and 1.5x the trace distance,
//!   `max` one pass and 3x, `raw` the reflection denoisers off (for Ray Reconstruction's raw reflections, `LARP_RR_RAW`).
//! - `LARP_RT_EXPERIMENTAL=1`: the High row of the ray-tracing table traces screen-space reflections in 32 steps (the title's 24). The
//!   full-resolution Ultra row of the same switch in larp is not here: it needs the reflections' setup and teardown hooks of `merged_title`'s
//!   Ultra GI guards.
//!
//! Every value is compared with the title's own of this build before anything is written; one that differs leaves both switches doing nothing.
//!
//! From our earlier larp (picks155x `crates/larp-hle/src/rtultra.rs`, its preset and High-row parts), a port of larp-more-better v0.6.3's
//! "RT Ultra quality preset overrides" (REA, GPL-3.0-or-later). Its guards are `merged_title::ultra_gi`'s. Not watched in play.
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering::*};

/// The ray-tracing table's High row (0x100 bytes a row): its screen-space steps and its probe atlas.
const HIGH: usize = 0x06b4_d960;
const HIGH_STEPS: usize = HIGH + 0x40;
const HIGH_ATLAS: usize = HIGH + 0xf0;
const HIGH_ROUGH: usize = HIGH + 0x70;
// The reflections.
const SR_MIN_ALPHA2: usize = 0x06b4_df00;
const SR_CAP1: usize = 0x06b4_df18;
const SR_CAP2: usize = 0x06b4_df1c;
const SR_DENOISE: usize = 0x06b4_df28;
const SR_MIN_BLEND: usize = 0x06b4_df40;
const SR_RAMP: usize = 0x06b4_df48;
const SR_TRACE4: usize = 0x06b4_e010;
const SR_SPATIAL: usize = 0x06b4_e030;
// Global illumination.
const GI_SCREEN_WEIGHT: usize = 0x06b4_dc94;
const GI_SCREEN_HYST: usize = 0x06b4_dc98;
const GI_HYST1: usize = 0x06b4_dd94;
const GI_HYST2: usize = 0x06b4_dd9c;
const GI_ITERS: usize = 0x06b4_de20;
const GI_BATCH: usize = 0x06b4_de24;
const GI_HYST3: usize = 0x06b4_de28;
// Local shadows.
const LS_BLEND: usize = 0x06b5_31dc;
const LS_BASE1: usize = 0x06b5_321c;
const LS_BASE2: usize = 0x06b5_3224;

const STOCK_MIN_ALPHA2: [f32; 2] = [0.025, 0.05];
const STOCK_TRACE4: [f32; 4] = [75.0, 150.0, 75.0, 75.0];
const STOCK_LS: [f32; 3] = [1.0, 0.25, 0.75];

#[derive(Clone, Copy, Debug, PartialEq)]
struct Tune {
    denoise: bool,
    spatial: i32,
    cap: i32,
    ramp: f32,
    min_blend: f32,
    min_alpha_scale: f32,
    trace_scale: f32,
    screen_hyst: f32,
    screen_weight: f32,
    hyst: [f32; 3],
    iters: i32,
    batch: u32,
    ls: [f32; 3],
}

/// Two reflection denoiser passes, 1.5x the trace distance, a faster GI.
const CRISP: Tune = Tune {
    denoise: true,
    spatial: 2,
    cap: 2,
    ramp: 3.0,
    min_blend: 0.15,
    min_alpha_scale: 2.0,
    trace_scale: 1.5,
    screen_hyst: 0.94,
    screen_weight: 5.0,
    hyst: [0.94, 0.90, 0.90],
    iters: 1,
    batch: 12,
    ls: STOCK_LS,
};

/// One pass, 3x the trace distance, the fastest GI.
const MAX: Tune = Tune {
    denoise: true,
    spatial: 1,
    cap: 1,
    ramp: 2.0,
    min_blend: 0.25,
    min_alpha_scale: 3.0,
    trace_scale: 3.0,
    screen_hyst: 0.86,
    screen_weight: 3.5,
    hyst: [0.90, 0.82, 0.85],
    iters: 3,
    batch: 24,
    ls: [0.88, 0.35, 0.82],
};

/// The reflection denoisers off: one sample on to the upscaler.
const RAW: Tune = Tune {
    denoise: false,
    spatial: 0,
    cap: 1,
    ramp: 1.5,
    min_blend: 0.30,
    min_alpha_scale: 4.0,
    trace_scale: 1.5,
    screen_hyst: 0.94,
    screen_weight: 5.0,
    hyst: [0.94, 0.90, 0.90],
    iters: 1,
    batch: 12,
    ls: STOCK_LS,
};

/// `LARP_RT_ULTRA`'s preset; none: off (also for a word it does not know, which is said).
fn preset_of(value: Option<&str>) -> Option<(&'static str, Tune)> {
    match value.map(|v| v.trim().to_ascii_lowercase()).as_deref() {
        None | Some("" | "off" | "0" | "false") => None,
        Some("crisp" | "auto") => Some(("crisp", CRISP)),
        Some("max") => Some(("max", MAX)),
        Some("raw" | "rr") => Some(("raw", RAW)),
        Some(other) => {
            tracing::warn!("LARP_RT_ULTRA={other}: crisp, max, raw or auto; left off");
            None
        }
    }
}

fn preset() -> Option<(&'static str, Tune)> {
    static PRESET: OnceLock<Option<(&'static str, Tune)>> = OnceLock::new();
    *PRESET.get_or_init(|| preset_of(std::env::var("LARP_RT_ULTRA").ok().as_deref()))
}

/// The values this build has where the switches write, as `(name, rva, f32 or i32 bits)` read and compared before anything is written.
fn unlike(read: impl Fn(usize) -> u32) -> Vec<&'static str> {
    let f = |rva| f32::from_bits(read(rva));
    let i = |rva| read(rva) as i32;
    let near = |a: f32, b: f32| (a - b).abs() < 1e-4;
    let checks: [(&str, bool); 11] = [
        ("High row steps", i(HIGH_STEPS) == 24),
        ("High row probe atlas", i(HIGH_ATLAS) == 16),
        ("High row roughness", near(f(HIGH_ROUGH), 0.5) && near(f(HIGH_ROUGH + 4), 0.75)),
        ("reflections' ramp", near(f(SR_RAMP), 8.0)),
        ("reflections' blend", near(f(SR_MIN_BLEND), 0.05)),
        ("reflections' alpha", near(f(SR_MIN_ALPHA2), STOCK_MIN_ALPHA2[0]) && near(f(SR_MIN_ALPHA2 + 4), STOCK_MIN_ALPHA2[1])),
        ("reflections' trace distance", near(f(SR_TRACE4), STOCK_TRACE4[0]) && near(f(SR_TRACE4 + 4), STOCK_TRACE4[1])),
        ("screen probes", near(f(GI_SCREEN_HYST), 0.995) && near(f(GI_SCREEN_WEIGHT), 8.0)),
        ("radiance cache", near(f(GI_HYST1), 0.995) && near(f(GI_HYST2), 0.95) && near(f(GI_HYST3), 0.95)),
        ("radiance cache rate", i(GI_ITERS) == 1 && i(GI_BATCH) == 8),
        ("local shadows", near(f(LS_BLEND), STOCK_LS[0]) && near(f(LS_BASE1), STOCK_LS[1]) && near(f(LS_BASE2), STOCK_LS[2])),
    ];
    checks.into_iter().filter(|(_, same)| !same).map(|(name, _)| name).collect()
}

/// What the preset writes, as `(rva, bits)`: 4-byte values, except the denoiser switch (one byte, `0` or `1` as the bits).
fn writes(t: &Tune) -> Vec<(usize, u32)> {
    let alpha = STOCK_MIN_ALPHA2.map(|a| (a * t.min_alpha_scale).clamp(0.005, 0.5));
    let trace = STOCK_TRACE4.map(|d| (d * t.trace_scale).clamp(50.0, 600.0));
    let f = f32::to_bits;
    let mut all = vec![
        (SR_DENOISE, u32::from(t.denoise)),
        (SR_SPATIAL, (if t.denoise { t.spatial } else { 0 }) as u32),
        (SR_CAP1, t.cap as u32),
        (SR_CAP2, t.cap as u32),
        (SR_RAMP, f(t.ramp)),
        (SR_MIN_BLEND, f(t.min_blend)),
        (SR_MIN_ALPHA2, f(alpha[0])),
        (SR_MIN_ALPHA2 + 4, f(alpha[1])),
    ];
    all.extend(trace.iter().enumerate().map(|(k, &d)| (SR_TRACE4 + 4 * k, f(d))));
    all.extend([
        (GI_SCREEN_HYST, f(t.screen_hyst)),
        (GI_SCREEN_WEIGHT, f(t.screen_weight)),
        (GI_HYST1, f(t.hyst[0])),
        (GI_HYST2, f(t.hyst[1])),
        (GI_HYST3, f(t.hyst[2])),
        (GI_ITERS, t.iters as u32),
        (GI_BATCH, t.batch),
        (LS_BLEND, f(t.ls[0])),
        (LS_BASE1, f(t.ls[1])),
        (LS_BASE2, f(t.ls[2])),
    ]);
    all
}

static BASE: AtomicUsize = AtomicUsize::new(0);
static TUNED: OnceLock<Vec<(usize, u32)>> = OnceLock::new();
/// Frames on which a value of the title's was found and ours written again (said a few times).
static AGAIN: AtomicU32 = AtomicU32::new(0);

/// Checks the title's values and takes what is asked; nothing when nothing is.
///
/// # Safety
/// See [`super::install`].
pub(super) unsafe fn install(base: usize) {
    let experimental = std::env::var("LARP_RT_EXPERIMENTAL").is_ok_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "on" | "true" | "yes"));
    let preset = preset();
    if preset.is_none() && !experimental {
        return;
    }
    // SAFETY: by contract: the title's data of this build, 4 bytes at each place named.
    let read = |rva: usize| unsafe { ((base + rva) as *const u32).read_volatile() };
    let bad = unlike(read);
    if !bad.is_empty() {
        tracing::warn!("the engine: LARP_RT_ULTRA / LARP_RT_EXPERIMENTAL: the title's values are not this build's ({}); left off", bad.join(", "));
        return;
    }
    if experimental {
        // SAFETY: as above; before the title runs.
        unsafe { ((base + HIGH_STEPS) as *mut i32).write_volatile(32) };
        tracing::info!("the engine: the High ray-tracing row's screen-space reflections in 32 steps (LARP_RT_EXPERIMENTAL)");
    }
    if let Some((name, tune)) = preset {
        let _ = TUNED.set(writes(&tune));
        BASE.store(base, Release);
        tracing::info!("the engine: the {name} denoiser preset for ray-traced reflections, GI and local shadows (LARP_RT_ULTRA)");
    }
}

/// Before a frame the engine begins: the preset's values where the title's are found.
pub(crate) fn frame() {
    let base = BASE.load(Acquire);
    let Some(tuned) = TUNED.get().filter(|_| base != 0) else { return };
    let mut wrote = false;
    for &(rva, bits) in tuned {
        // SAFETY: the title's data of this build, checked at `install`; the denoiser switch is one byte, the rest 4.
        unsafe {
            if rva == SR_DENOISE {
                let at = (base + rva) as *mut u8;
                if u32::from(at.read_volatile()) != bits {
                    at.write_volatile(bits as u8);
                    wrote = true;
                }
            } else {
                let at = (base + rva) as *mut u32;
                if at.read_volatile() != bits {
                    at.write_volatile(bits);
                    wrote = true;
                }
            }
        }
    }
    if wrote && AGAIN.fetch_add(1, Relaxed) < 4 {
        tracing::info!("the engine: the denoiser preset written (LARP_RT_ULTRA)");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_presets_keep_their_values_in_range() {
        for t in [CRISP, MAX, RAW] {
            assert!(t.ramp >= 1.0 && t.min_blend <= 0.5 && t.trace_scale <= 3.0);
            assert!(t.hyst.iter().all(|h| (0.5..1.0).contains(h)));
        }
        assert!(!RAW.denoise && RAW.spatial == 0);
        let raw = writes(&RAW);
        assert!(raw.contains(&(SR_DENOISE, 0)) && raw.contains(&(SR_SPATIAL, 0)));
        let max = writes(&MAX);
        assert!(max.contains(&(SR_TRACE4 + 4, 450f32.to_bits())), "150 m x3");
        assert_eq!(writes(&CRISP).len(), 22);
    }

    #[test]
    fn the_switch_s_words() {
        assert_eq!(preset_of(None), None);
        assert_eq!(preset_of(Some("off")), None);
        assert_eq!(preset_of(Some("other")), None);
        assert_eq!(preset_of(Some(" Auto ")).map(|p| p.0), Some("crisp"));
        assert_eq!(preset_of(Some("rr")).map(|p| p.0), Some("raw"));
        assert_eq!(preset_of(Some("max")).map(|p| p.1), Some(MAX));
    }

    #[test]
    fn only_this_build_s_values_are_taken() {
        let stock = |rva: usize| -> u32 {
            let f = f32::to_bits;
            match rva {
                HIGH_STEPS => 24,
                HIGH_ATLAS => 16,
                HIGH_ROUGH => f(0.5),
                r if r == HIGH_ROUGH + 4 => f(0.75),
                SR_RAMP => f(8.0),
                SR_MIN_BLEND => f(0.05),
                SR_MIN_ALPHA2 => f(0.025),
                r if r == SR_MIN_ALPHA2 + 4 => f(0.05),
                SR_TRACE4 => f(75.0),
                r if r == SR_TRACE4 + 4 => f(150.0),
                GI_SCREEN_HYST | GI_HYST1 => f(0.995),
                GI_SCREEN_WEIGHT => f(8.0),
                GI_HYST2 | GI_HYST3 => f(0.95),
                GI_ITERS => 1,
                GI_BATCH => 8,
                LS_BLEND => f(1.0),
                LS_BASE1 => f(0.25),
                LS_BASE2 => f(0.75),
                _ => 0,
            }
        };
        assert!(unlike(stock).is_empty());
        assert_eq!(unlike(|rva| if rva == GI_BATCH { 12 } else { stock(rva) }), ["radiance cache rate"]);
    }
}
