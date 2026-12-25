//! Presets: Native (the default), Recommended for this PC, Performance,
//! and the opt-in Maximum Quality set. A preset is a set of options plus
//! picture settings for `settings.ini`, each change with the reason it was
//! made, so the window can say why. Anything else the user changes makes
//! the state "Custom". No preset relaxes a gate or forces frame generation.

use super::graphics;
use super::options;
use super::recommend::{self, Advice, Guard, Place};
use super::{Console, Settings};
use crate::engine::ini::IniDoc;
use crate::system::{GIB, GpuVendor, Hardware};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Preset {
    /// The console's picture, every gate on, no option: a fresh config.
    Native,
    /// The engine's own recommendation for this PC (the F10 table).
    Recommended,
    /// Recommended plus an upscaler.
    Performance,
    /// Settings raised above the console's, on Series X, by video memory.
    /// Changes the picture. Opt-in only, never the default.
    MaxDetail,
}

/// The preset a first run starts on: the console's picture.
/// "Recommended for this PC" stays a button.
pub const FIRST_RUN: Preset = Preset::Native;

impl Preset {
    pub const ALL: [Preset; 4] = [
        Preset::Native,
        Preset::Recommended,
        Preset::Performance,
        Preset::MaxDetail,
    ];
    pub fn key(self) -> &'static str {
        match self {
            Preset::Native => "preset.native",
            Preset::Recommended => "preset.recommended",
            Preset::Performance => "preset.performance",
            Preset::MaxDetail => "preset.max_detail",
        }
    }
}

/// The Maximum Quality set: `(key, value, step)`. It only ever raises a
/// setting above the console's values (a row is skipped where the file
/// already holds that value or a higher one), and the step says from how
/// much video memory a row is used (see [`step_of`]).
///
/// Adapted from vodka's launcher `proDetail` (GPL-3.0, see CREDITS.md) and
/// the "highest" preset of a third-party launcher (GPL-3.0). Left out on
/// purpose: ultra global illumination (stripes on metal), high reflections
/// and mirrors (crash reports), ultra sun shadows (+256 MB), ray-traced
/// shadows above low (missing tree shadows, blocks on people), map MSAA
/// (video memory keeps growing), and the CPU-bound distance and crowd rows.
/// Variable-rate shading stays off (it lowers the picture). Untested in
/// this engine.
pub const MAX_DETAIL: &[(&str, &str, u8)] = &[
    // Step 1: the picture rows, small cost.
    ("global_illumination_quality", "high", 1),
    ("reflection_quality", "medium", 1),
    ("directional_shadow_quality", "high", 1),
    ("local_shadow_quality", "high", 1),
    ("shadow_soft_shadows", "high", 1),
    ("directional_screen_space_shadow_quality", "2", 1),
    ("lighting_quality", "high", 1),
    ("particle_quality", "high", 1),
    ("subsurface_scatter_quality", "high", 1),
    ("tessellation", "high", 1),
    ("water_quality", "high", 1),
    ("decal_quality", "high", 1),
    ("deepsurface_quality", "high", 1),
    ("fur_display_quality", "high", 1),
    ("hair_gpu_memory_budget", "high", 1),
    ("hair_simulation_quality", "high", 1),
    ("pom_quality", "high", 1),
    ("shadow_alpha_shadow_quality", "high", 1),
    ("shadow_alpha_tinted_shadows", "on", 1),
    ("shadow_grass_shadows", "high", 1),
    ("shadow_long_shadows", "on", 1),
    ("shadow_particle_shadows", "on", 1),
    ("volumetrics_raymarch_resolution_unclamped", "on", 1),
    ("water_lighting_quality", "high", 1),
    ("water_simulation_quality", "high", 1),
    ("water_surface_wave_sim_quality", "high", 1),
    ("vrs_enabled", "off", 1),
    // Step 3: the texture limits and the first ray-traced shadows.
    ("vehicle_texture_limit", "ultra", 3),
    ("people_texture_limit", "high", 3),
    ("people_props_texture_limit", "high", 3),
    ("vehicle_hd_count", "2", 3),
    ("rt_directional_shadows", "low", 3),
    ("rt_dynamic_shadows", "on", 3),
    // Step 4: ray-tracing structure, cards with 15 GB or more (not RDNA 2).
    ("bvh_quality", "ultra", 4),
    ("rt_lod_light_shadows", "on", 4),
];

/// Keys an earlier version of this set wrote and this one does not: they
/// are still put back to the console's value by Native.
pub const MAX_DETAIL_DROPPED: &[&str] = &[
    "mirror_quality",
    "map_msaa",
    "texture_quality",
    "volumetrics_quality",
    "volumetrics_lighting_quality",
    "texture_streaming_quality",
    "weapon_texture_limit",
    "timecycle_quality",
    "tree_tessellation_enabled",
    "async_compute_enabled",
    "damage_models_enabled",
    "decoration_texture_shift",
];

/// Rows that are written as they are, not only raised: they only lower a
/// cost or a flaw (variable-rate shading off).
const FORCED: &[&str] = &["vrs_enabled"];

/// How far the set goes on this card (the video memory steps): 0 none
/// (6.5 GB or less), 1 the picture rows (8.5 GB or less), 2 the same (under
/// 11 GB), 3 + the texture limits (under 15 GB, and RDNA 2 at any size),
/// 4 + the ray-tracing rows. An unknown card gets step 1.
pub fn step_of(hw: &Hardware) -> u8 {
    let Some(vram) = hw.vram.filter(|&v| v > 0) else {
        return 1;
    };
    let tenth = GIB / 10;
    if vram <= 65 * tenth {
        0
    } else if vram <= 85 * tenth {
        1
    } else if vram < 11 * GIB {
        2
    } else if vram < 15 * GIB || hw.gpu_family == crate::system::GpuFamily::Rdna2 {
        3
    } else {
        4
    }
}

/// One change of a preset and why: `what` / `why` are i18n keys whose
/// `{v}` is filled with `value` / `detail`.
#[derive(Clone, Debug, PartialEq)]
pub struct Reason {
    pub what: &'static str,
    pub value: String,
    pub why: &'static str,
    pub detail: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Plan {
    pub options: Vec<&'static str>,
    /// `(section, key, value)` for `settings.ini`.
    pub graphics: Vec<(&'static str, &'static str, String)>,
    /// The launcher's console, when the preset picks one.
    pub console: Option<Console>,
    /// Keys set only by what the file holds now (a guarded line): not part
    /// of the preset's identity.
    pub loose: Vec<&'static str>,
    pub reasons: Vec<Reason>,
    /// What the preset does not set: said, never done.
    pub advice: Vec<Advice>,
}

impl Plan {
    fn set(&mut self, key: &'static str, value: &str) {
        let section = graphics::find(key).map(|s| s.section).unwrap_or("picture");
        self.graphics.retain(|(_, k, _)| *k != key);
        self.graphics.push((section, key, value.to_string()));
    }
    pub fn value(&self, key: &str) -> Option<&str> {
        self.graphics
            .iter()
            .find(|(_, k, _)| *k == key)
            .map(|(_, _, v)| v.as_str())
    }
    fn why(
        &mut self,
        what: &'static str,
        value: impl Into<String>,
        why: &'static str,
        detail: impl Into<String>,
    ) {
        self.reasons.push(Reason {
            what,
            value: value.into(),
            why,
            detail: detail.into(),
        });
    }
}

/// The keys a preset decides; the rest (resolution, frame cap, HDR, ...)
/// stay the user's.
pub const PRESET_KEYS: &[&str] = &[
    "upscaler",
    "upscaler_mode",
    "upscaler_sharpening",
    "frame_generation",
    "frame_warp",
    "texture_detail",
];

fn is_max_detail_key(key: &str) -> bool {
    MAX_DETAIL.iter().any(|(k, _, _)| *k == key) || MAX_DETAIL_DROPPED.contains(&key)
}

/// A key the presets decide: [`PRESET_KEYS`] and the PS5 Pro set.
pub fn is_preset_key(key: &str) -> bool {
    PRESET_KEYS.contains(&key) || is_max_detail_key(key)
}

/// The console's picture.
fn console_picture() -> Plan {
    let mut p = Plan::default();
    p.set("upscaler", "off");
    p.set("upscaler_mode", "default");
    p.set("upscaler_sharpening", "off");
    p.set("frame_generation", "off");
    p.set("frame_warp", "off");
    p.set("texture_detail", "full");
    for (k, _, _) in MAX_DETAIL {
        p.set(k, "default");
    }
    for k in MAX_DETAIL_DROPPED {
        p.set(k, "default");
    }
    p
}

/// The reason line's `what` key of a recommended key.
fn what_of(key: &str) -> &'static str {
    match key {
        "console" => "why.console",
        "resolution" => "why.resolution",
        "upscaler_mode" => "why.upscaler_mode",
        "texture_detail" => "why.textures",
        "frame_generation" => "why.frame_generation",
        _ => "why.gi",
    }
}

/// The engine's recommendation for this PC, against the file now: the
/// lines its F10 review would apply. The preset's own keys follow the
/// table; other keys only where their guard holds. The menu file's budgets
/// stay the engine's (the launcher never writes them).
fn recommended(p: &mut Plan, hw: &Hardware, doc: &IniDoc) {
    let prop = recommend::propose(hw);
    p.advice = prop.advice.clone();
    for l in &prop.lines {
        if l.place == Place::Menu {
            if l.key == "console" {
                p.console = Some(Console::SeriesS);
                p.why(what_of(l.key), "Series S", l.why, "");
            }
            continue;
        }
        // (A line for a key the program has no row for is not its.)
        if graphics::find(l.key).is_none() {
            continue;
        }
        let now = graphics::value_of(l.key, doc);
        if l.guard != Guard::Always {
            p.loose.push(l.key);
        }
        // Frame generation needs an upscaler (the title's own has none).
        if l.key == "frame_generation" && p.value("upscaler") == Some("off") {
            continue;
        }
        if !recommend::holds(l.guard, &now) {
            continue;
        }
        p.set(l.key, l.value);
        p.why(what_of(l.key), l.value, l.why, "");
    }
}

/// `value` is above what the file holds for `key` (a value the file does
/// not hold is the console's, so anything offered raises it). Values rank
/// by their place in the setting's own list.
fn raises(key: &str, value: &str, doc: &IniDoc) -> bool {
    let Some(s) = graphics::find(key) else {
        return true;
    };
    let now = s.current(doc);
    let rank = |v: &str| s.values.iter().position(|x| *x == v);
    if now == "default" {
        return true;
    }
    match (rank(&now), rank(value)) {
        (Some(a), Some(b)) => b > a,
        _ => true,
    }
}

/// A preset for this PC, given the settings file now (`IniDoc::default()`
/// for a fresh one).
pub fn plan(preset: Preset, hw: &Hardware, doc: &IniDoc) -> Plan {
    // Every preset: the console's picture and all six gates.
    let mut p = console_picture();
    if preset == Preset::Native {
        p.why("why.native", "", "why.native.because", "");
        return p;
    }
    let (cores, threads) = (hw.cores.unwrap_or(0), hw.threads.unwrap_or(0));
    if cores >= 6 && threads >= 12 {
        p.options.push("thread_layout");
        p.why(
            "why.thread_layout",
            "",
            "why.thread_layout.because",
            format!("{cores}C/{threads}T"),
        );
    }
    if preset == Preset::MaxDetail {
        p.console = Some(Console::SeriesX);
        // Only raises: a row left out keeps what the file holds (Native's
        // "default" for these keys does not apply here).
        p.graphics.retain(|(_, k, _)| !is_max_detail_key(k));
        let step = step_of(hw);
        for (k, v, from) in MAX_DETAIL {
            if *from > step {
                continue;
            }
            if !FORCED.contains(k) && !raises(k, v, doc) {
                continue;
            }
            p.set(k, v);
        }
        p.why("why.max_detail", "", "why.max_detail.because", "");
        return p;
    }
    if preset == Preset::Performance {
        let nvidia_rtx = hw.gpu_vendor == GpuVendor::Nvidia && hw.gpu_family.supported();
        let upscaler = if nvidia_rtx { "dlss" } else { "fsr" };
        p.set("upscaler", upscaler);
    }
    recommended(&mut p, hw, doc);
    if preset == Preset::Performance {
        let vram = hw.vram.unwrap_or(0);
        let upscaler = p.value("upscaler").unwrap_or("fsr").to_string();
        let mode = if vram > 0 && vram < 9 * GIB {
            "performance"
        } else {
            "balanced"
        };
        p.set("upscaler_mode", mode);
        p.reasons.retain(|r| r.what != "why.upscaler_mode");
        p.why(
            "why.upscaler",
            format!("{upscaler} {mode}"),
            "why.upscaler.because",
            hw.gpu_vendor.name(),
        );
        // No preset relaxes a gate: those switches are manual, on Options.
    }
    p
}

/// Maximum Quality is short of memory on this card: no rows at its size
/// (6.5 GB or less), or the VRAM estimate for it (the file now with the set
/// applied) not a fit. `false` when the card's memory is not known.
pub fn max_detail_short(hw: &Hardware, doc: &IniDoc) -> bool {
    if hw.vram.filter(|&v| v > 0).is_none() {
        return false;
    }
    if step_of(hw) == 0 {
        return true;
    }
    let p = plan(Preset::MaxDetail, hw, doc);
    let mut after = doc.clone();
    for (sec, k, v) in &p.graphics {
        after.set(sec, k, v);
    }
    let fit = super::vram::fit(hw, &super::vram::Picture::read(Console::SeriesX, &after));
    fit.verdict != super::vram::Verdict::Fits
}

/// Applies a plan: the options replace the current ones, the picture
/// settings go to `settings.ini` (backed up first, written atomically).
pub fn apply(
    plan: &Plan,
    settings: &mut Settings,
    settings_ini: &std::path::Path,
) -> std::io::Result<bool> {
    settings.options.clear();
    settings.choices.clear();
    for id in &plan.options {
        settings.set_option(id, true);
    }
    if let Some(c) = plan.console {
        settings.console = c;
    }
    let changes: Vec<(&str, &str, &str)> = plan
        .graphics
        .iter()
        .map(|(s, k, v)| (*s, *k, v.as_str()))
        .collect();
    crate::engine::ini::apply(settings_ini, &changes)
}

/// The preset the current state matches, if any (`None` = Custom).
pub fn current(settings: &Settings, doc: &IniDoc, hw: &Hardware) -> Option<Preset> {
    Preset::ALL
        .into_iter()
        .find(|&p| matches(&plan(p, hw, doc), settings, doc))
}

fn matches(plan: &Plan, settings: &Settings, doc: &IniDoc) -> bool {
    let mut want: Vec<&str> = plan.options.clone();
    want.sort_unstable();
    let have: Vec<&str> = settings.options.iter().copied().collect();
    if want != have {
        return false;
    }
    if plan.console.is_some_and(|c| c != settings.console) {
        return false;
    }
    // Only the preset's own keys tell presets apart; a one-off fix (4K down
    // to 1080p) or a guarded line is not part of it.
    let mut own = plan
        .graphics
        .iter()
        .filter(|(_, k, _)| is_preset_key(k) && !plan.loose.contains(k));
    own.all(|(_, k, v)| {
        let now = graphics::value_of(k, doc);
        // `upscaler_mode` means nothing with the title's own upscaler.
        if *k == "upscaler_mode" && graphics::value_of("upscaler", doc) == "off" && v == "default" {
            return true;
        }
        now == *v
    })
}

/// Every option id a preset may turn on exists (checked by the tests).
pub fn all_preset_options() -> Vec<&'static str> {
    let rich = Hardware {
        cores: Some(16),
        threads: Some(32),
        vram: Some(6 * GIB),
        ..Default::default()
    };
    let mut v: Vec<&str> = Vec::new();
    for p in Preset::ALL {
        v.extend(plan(p, &rich, &IniDoc::default()).options);
    }
    v.sort_unstable();
    v.dedup();
    v.retain(|id| options::find(id).is_some());
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fsutil::test_dir;
    use crate::system::{Display, GpuFamily};

    /// A plan for a fresh settings file.
    fn plan(p: Preset, hw: &Hardware) -> Plan {
        super::plan(p, hw, &IniDoc::default())
    }

    #[test]
    fn presets_are_of_the_programs_own_rows() {
        let hw = this_pc();
        // A fresh file: every row at the program's own value.
        let doc = IniDoc::default();
        let s = Settings::default();
        for p in Preset::ALL {
            let plan = super::plan(p, &hw, &doc);
            for (sec, k, _) in &plan.graphics {
                let row = graphics::find(k).unwrap_or_else(|| panic!("{p:?}: {k}"));
                assert_eq!(row.section, *sec, "{k}");
            }
        }
        // `default` is the program's own value, the console's: Native matches a fresh file
        // without a line written.
        assert_eq!(current(&s, &doc, &hw), Some(Preset::Native));
        // Frame generation stays off by default there: Performance writes no 2x.
        let perf = super::plan(Preset::Performance, &hw, &doc);
        assert_eq!(perf.value("frame_generation"), Some("off"));
        assert_eq!(perf.value("upscaler"), Some("fsr"));
        let dir = test_dir("preset-native");
        let ini = dir.join("settings.ini");
        for p in Preset::ALL {
            let mut s = Settings::default();
            let doc = IniDoc::load(&ini).unwrap_or_default();
            apply(&super::plan(p, &hw, &doc), &mut s, &ini).unwrap();
            let doc = IniDoc::load(&ini).unwrap();
            assert_eq!(current(&s, &doc, &hw), Some(p), "{p:?}");
        }
        assert!(!max_detail_short(&hw, &IniDoc::default()));
    }

    /// The user's PC: RX 6700 XT 12 GB, Ryzen 5 5500GT 6C/12T, 24 GB, 1080p.
    fn this_pc() -> Hardware {
        Hardware {
            gpu: Some("AMD Radeon RX 6700 XT".into()),
            gpu_vendor: GpuVendor::Amd,
            gpu_family: GpuFamily::Rdna2,
            vram: Some(12272 << 20),
            cores: Some(6),
            threads: Some(12),
            ram: Some(24 * GIB),
            display: Some(Display {
                width: 1920,
                height: 1080,
                refresh_hz: Some(200),
                hdr: false,
            }),
            ..Default::default()
        }
    }

    #[test]
    fn every_preset_on_this_pc() {
        let hw = this_pc();
        let doc = IniDoc::default();
        let rec = super::plan(Preset::Recommended, &hw, &doc);
        assert_eq!(rec.options, ["thread_layout"]);
        assert_eq!(rec.console, Some(Console::SeriesS));
        assert_eq!(rec.value("upscaler"), Some("off"));
        assert_eq!(rec.value("upscaler_mode"), Some("quality"));
        assert_eq!(rec.value("texture_detail"), Some("full"));
        assert_eq!(
            rec.value("frame_generation"),
            Some("off"),
            "the file's choice stays"
        );
        assert_eq!(rec.value("resolution"), None, "1080p display");
        assert_eq!(rec.advice, [Advice::OptiScalerOnAmd, Advice::AmdMenus]);
        let perf = super::plan(Preset::Performance, &hw, &doc);
        assert_eq!(perf.value("upscaler"), Some("fsr"));
        assert_eq!(perf.value("upscaler_mode"), Some("balanced"));
        assert_eq!(perf.value("frame_generation"), Some("off"));
        let max = super::plan(Preset::MaxDetail, &hw, &doc);
        assert_eq!(max.console, Some(Console::SeriesX));
        assert_eq!(max.value("rt_dynamic_shadows"), Some("on"));
        assert_eq!(max.value("frame_generation"), Some("off"));
        assert_eq!(max.value("upscaler"), Some("off"));
        assert!(
            max.options
                .iter()
                .all(|id| options::find(id).is_some_and(|o| o.gate.is_none()))
        );
        let native = super::plan(Preset::Native, &hw, &doc);
        assert_eq!(native.console, None, "Native keeps the console");
        assert_eq!(native.value("rt_dynamic_shadows"), Some("default"));
        // Frame generation stays off by default (G3).
        let fresh = plan(Preset::Performance, &hw);
        assert_eq!(fresh.value("frame_generation"), Some("off"));
        assert_eq!(
            plan(Preset::Recommended, &hw).value("frame_generation"),
            Some("off")
        );
    }

    #[test]
    fn the_maximum_quality_set_uses_offered_values_and_leaves_out_the_risky_rows() {
        for (k, v, step) in MAX_DETAIL {
            let s = graphics::find(k).unwrap_or_else(|| panic!("{k}: not a setting"));
            assert!(s.values.contains(v), "{k} = {v}");
            assert!((1..=4).contains(step), "{k}");
        }
        for k in MAX_DETAIL_DROPPED {
            assert!(graphics::find(k).is_some(), "{k}");
            assert!(!MAX_DETAIL.iter().any(|(m, _, _)| m == k), "{k}");
        }
        let get = |key: &str| MAX_DETAIL.iter().find(|(k, _, _)| *k == key);
        // Left out with reasons: ultra GI, high reflections and mirrors, MSAA, RT shadows above low.
        assert_eq!(get("global_illumination_quality").unwrap().1, "high");
        assert_eq!(get("reflection_quality").unwrap().1, "medium");
        assert!(get("mirror_quality").is_none() && get("map_msaa").is_none());
        assert_eq!(get("vrs_enabled").unwrap().1, "off");
        assert_eq!(get("rt_directional_shadows").unwrap().1, "low");
        assert_eq!(get("rt_dynamic_shadows").unwrap().1, "on");
    }

    fn rank_of(key: &str, value: &str) -> usize {
        let s = graphics::find(key).unwrap();
        s.values.iter().position(|v| *v == value).unwrap()
    }

    #[test]
    fn maximum_quality_only_raises_and_goes_by_video_memory() {
        let mut hw = pc(12, 6, GpuVendor::Amd, GpuFamily::Rdna2);
        let mut doc = IniDoc::default();
        doc.set("untested", "directional_shadow_quality", "ultra");
        doc.set("untested", "local_shadow_quality", "low");
        doc.set("untested", "vrs_enabled", "on");
        let p = super::plan(Preset::MaxDetail, &hw, &doc);
        // Above the file's: skipped. Below: raised. Forced off.
        assert_eq!(p.value("directional_shadow_quality"), None);
        assert_eq!(p.value("local_shadow_quality"), Some("high"));
        assert_eq!(p.value("vrs_enabled"), Some("off"));
        // Nothing it writes is below what the file held.
        for (_, k, v) in &p.graphics {
            if *k != "vrs_enabled" {
                let now = graphics::find(k).unwrap().current(&doc);
                if now != "default" {
                    assert!(rank_of(k, v) > rank_of(k, &now), "{k}");
                }
            }
        }
        // 12 GB RDNA 2: step 3, no ray-tracing structure rows.
        assert_eq!(step_of(&hw), 3);
        assert_eq!(p.value("vehicle_texture_limit"), Some("ultra"));
        assert_eq!(p.value("bvh_quality"), None);
        assert_eq!(p.value("rt_lod_light_shadows"), None);
        hw.gpu_family = GpuFamily::Rdna2;
        hw.vram = Some(16 * GIB);
        assert_eq!(step_of(&hw), 3, "RDNA 2 stops at step 3");
        hw.gpu_family = GpuFamily::Rdna3;
        assert_eq!(step_of(&hw), 4);
        let big = super::plan(Preset::MaxDetail, &hw, &IniDoc::default());
        assert_eq!(big.value("bvh_quality"), Some("ultra"));
        hw.vram = Some(8 * GIB);
        assert_eq!(step_of(&hw), 1);
        let small = super::plan(Preset::MaxDetail, &hw, &IniDoc::default());
        assert_eq!(small.value("vehicle_texture_limit"), None);
        assert!(small.value("global_illumination_quality").is_some());
        hw.vram = Some(6 * GIB);
        assert_eq!(step_of(&hw), 0);
        let none = super::plan(Preset::MaxDetail, &hw, &IniDoc::default());
        assert!(none.value("global_illumination_quality").is_none());
        assert!(max_detail_short(&hw, &IniDoc::default()));
        // Native puts the old rows back too.
        let native = super::plan(Preset::Native, &hw, &IniDoc::default());
        assert_eq!(native.value("map_msaa"), Some("default"));
    }

    #[test]
    fn each_applied_preset_is_detected() {
        let hw = this_pc();
        let dir = test_dir("preset-detect");
        let ini = dir.join("settings.ini");
        std::fs::write(
            &ini,
            "[picture]
frame_generation = off
resolution = 3840x2160
",
        )
        .unwrap();
        for p in Preset::ALL {
            let mut s = Settings::default();
            let doc = IniDoc::load(&ini).unwrap();
            apply(&super::plan(p, &hw, &doc), &mut s, &ini).unwrap();
            let doc = IniDoc::load(&ini).unwrap();
            assert_eq!(current(&s, &doc, &hw), Some(p), "{p:?}");
        }
    }

    fn pc(vram_gb: u64, cores: usize, vendor: GpuVendor, family: GpuFamily) -> Hardware {
        Hardware {
            vram: Some(vram_gb * GIB),
            cores: Some(cores),
            threads: Some(cores * 2),
            gpu_vendor: vendor,
            gpu_family: family,
            ..Default::default()
        }
    }

    #[test]
    fn native_is_the_fair_picture() {
        let p = plan(Preset::Native, &Hardware::default());
        // Native carries no option and nothing that changes the picture.
        assert!(p.options.is_empty());
        let mut doc = IniDoc::default();
        for (s, k, v) in &p.graphics {
            doc.set(s, k, v);
        }
        assert!(graphics::picture_changes(&doc).is_empty());
        assert_eq!(
            current(&Settings::default(), &doc, &Hardware::default()),
            Some(Preset::Native)
        );
    }

    #[test]
    fn recommended_follows_the_hardware() {
        let big = plan(
            Preset::Recommended,
            &pc(12, 6, GpuVendor::Amd, GpuFamily::Rdna2),
        );
        assert_eq!(big.options, ["thread_layout"]);
        assert!(
            big.graphics
                .contains(&("picture", "texture_detail", "full".into()))
        );
        let small = plan(
            Preset::Recommended,
            &pc(8, 4, GpuVendor::Nvidia, GpuFamily::Rtx30),
        );
        assert!(small.options.is_empty());
        assert!(
            small
                .graphics
                .contains(&("picture", "texture_detail", "1 level down".into()))
        );
        let tiny = plan(
            Preset::Recommended,
            &pc(6, 4, GpuVendor::Amd, GpuFamily::Rdna2),
        );
        assert!(
            tiny.graphics
                .contains(&("picture", "texture_detail", "2 levels down".into()))
        );
        // Every change has its reason; Recommended never changes the upscaler.
        assert!(big.reasons.len() >= 2);
        assert!(
            big.graphics
                .contains(&("picture", "upscaler", "off".into()))
        );
        assert_eq!(all_preset_options(), ["thread_layout"]);
    }

    #[test]
    fn performance_picks_the_vendors_upscaler_and_keeps_every_gate() {
        let nv = plan(
            Preset::Performance,
            &pc(12, 8, GpuVendor::Nvidia, GpuFamily::Rtx40),
        );
        assert!(
            nv.graphics
                .contains(&("picture", "upscaler", "dlss".into()))
        );
        assert!(
            nv.options
                .iter()
                .all(|id| options::find(id).is_some_and(|o| o.gate.is_none())),
            "no preset relaxes a gate"
        );
        let amd = plan(
            Preset::Performance,
            &pc(8, 8, GpuVendor::Amd, GpuFamily::Rdna2),
        );
        assert!(
            amd.graphics
                .contains(&("picture", "upscaler", "fsr".into()))
        );
        assert!(
            amd.graphics
                .contains(&("picture", "upscaler_mode", "performance".into()))
        );
    }

    #[test]
    fn applying_a_preset_writes_the_file_and_is_detected() {
        let dir = test_dir("preset-apply");
        let ini = dir.join("settings.ini");
        std::fs::write(
            &ini,
            "[picture]\n; keep me\nupscaler = fsr\nframe_rate = 30\n",
        )
        .unwrap();
        let hw = pc(12, 6, GpuVendor::Amd, GpuFamily::Rdna2);
        let mut s = Settings::default();
        s.set_option("job_ring", true);
        let p = plan(Preset::Recommended, &hw);
        assert!(apply(&p, &mut s, &ini).unwrap());
        let doc = IniDoc::load(&ini).unwrap();
        assert_eq!(doc.get("upscaler"), Some("off"));
        assert_eq!(
            doc.get("frame_rate"),
            Some("30"),
            "the user's own keys stay"
        );
        assert!(std::fs::read_to_string(&ini).unwrap().contains("; keep me"));
        assert!(!s.is_on("job_ring"));
        assert_eq!(current(&s, &doc, &hw), Some(Preset::Recommended));
        s.set_option("anisotropy16", true);
        assert_eq!(current(&s, &doc, &hw), None, "Custom");
    }

    #[test]
    fn a_first_run_is_on_native() {
        // No csr.ini and no settings.ini yet: setup starts on Native, and
        // applying it leaves the console's picture (0 changes), not the
        // Recommended set.
        assert_eq!(FIRST_RUN, Preset::Native);
        let hw = this_pc();
        let dir = test_dir("preset-first-run");
        let ini = dir.join("settings.ini");
        let mut s = Settings::default();
        let doc = IniDoc::load(&ini).unwrap_or_default();
        let p = super::plan(FIRST_RUN, &hw, &doc);
        apply(&p, &mut s, &ini).unwrap();
        let doc = IniDoc::load(&ini).unwrap();
        assert!(graphics::picture_changes(&doc).is_empty());
        assert_eq!(current(&s, &doc, &hw), Some(Preset::Native));
        assert!(!s.is_on("thread_layout"));
    }
}
