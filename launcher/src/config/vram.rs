//! Does this picture fit the card's memory? An estimate per part (console,
//! output size, upscaler mode, frame generation, texture detail, Max
//! detail), a verdict, and the trims that would bring it back in. Advice
//! only: nothing here changes a setting.
//!
//! The model and its numbers are vodka's launcher `budget.ts` /
//! `vram-model.json` (GPL-3.0, see CREDITS.md), cut to the settings this
//! launcher has: no ray reconstruction, neural rendering or DLSS presets,
//! and no measured budget yet (always the card's memory minus a reserve).

use super::Console;
use crate::engine::ini::IniDoc;
use crate::system::{GpuVendor, Hardware};

// vram-model.json, in MiB.
const RESERVE_PERCENT: u64 = 12;
const RESERVE_MIN: u64 = 960;
const RESERVE_MAX: u64 = 1600;
const SPLIT: u64 = 10240;
const SERIES_S: [i64; 2] = [5650, 6150];
const SERIES_X: [i64; 2] = [6100, 7200];
const PRO: [i64; 2] = [950, 1100];
const AMD: [i64; 2] = [260, 120];
const TEXTURE_ONE: [i64; 2] = [150, 320];
const TEXTURE_TWO: [i64; 2] = [250, 560];
const OUTPUT_PIXELS: f64 = 2_073_600.0;
const INTERNAL_PIXELS: f64 = 921_600.0;
const OUTPUT_RATE: f64 = 105.0;
const OUTPUT_CLAMP: (i64, i64) = (-120, 2000);
const INTERNAL_RATE: f64 = 260.0;
const INTERNAL_CLAMP: (i64, i64) = (-180, 3000);
const FEATURE_RATE: f64 = 45.0;
const FG: [i64; 3] = [290, 340, 390];
const ALTERNATE_GENERATOR: i64 = 45;
const WARP: i64 = 310;
const WARP_WITH_FG: i64 = 90;
const WARP_RATE: f64 = 25.0;
const MARGIN_DIVISOR: i64 = 16;
const MARGIN_MIN: i64 = 384;
const OVER: i64 = 150;

/// Sizes the engine picks for its output when none is set, largest first.
const AUTO_SIZES: &[(u32, u32)] = &[
    (3840, 2400),
    (3840, 2160),
    (3440, 1440),
    (2560, 1600),
    (2560, 1440),
    (1920, 1200),
    (1920, 1080),
    (1680, 1050),
    (1664, 936),
    (1280, 800),
    (1280, 720),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    Fits,
    Tight,
    Over,
}

impl Verdict {
    pub fn key(self) -> &'static str {
        match self {
            Verdict::Fits => "vram.fits",
            Verdict::Tight => "vram.tight",
            Verdict::Over => "vram.over",
        }
    }
}

/// One part of the estimate: its text key and MiB.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Segment {
    pub id: &'static str,
    pub mb: i64,
}

/// A change that lowers the estimate: a `settings.ini` key, or `console`
/// (the launcher's own console choice).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Trim {
    pub key: &'static str,
    pub value: &'static str,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Fit {
    pub verdict: Verdict,
    pub estimate_mb: i64,
    pub budget_mb: i64,
    pub total_mb: i64,
    pub segments: Vec<Segment>,
    /// In order, each from the state the ones before it leave.
    pub trims: Vec<Trim>,
}

/// What the model reads: the console and the picture keys.
#[derive(Clone, Debug)]
pub struct Picture {
    pub console: Console,
    pub resolution: String,
    pub upscaler: String,
    pub upscaler_mode: String,
    pub frame_generation: String,
    pub frame_generator: String,
    pub frame_warp: String,
    pub texture_detail: String,
    pub max_detail: bool,
    /// The native program's own cap on the card's memory (its `card_budget`
    /// row, MB), when one is set: the budget is never above it.
    pub card_budget_mb: Option<i64>,
}

impl Picture {
    /// The program's file, by its own rows (`graphics::value_of`): its
    /// `default` is its own value (the title's upscaler, frame generation
    /// off, its generator by vendor).
    pub fn read(console: Console, doc: &IniDoc) -> Self {
        let v = |k: &str| super::graphics::value_of(k, doc);
        Self {
            console,
            resolution: v("resolution"),
            upscaler: v("upscaler"),
            upscaler_mode: v("upscaler_mode"),
            frame_generation: v("frame_generation"),
            frame_generator: v("frame_generator"),
            frame_warp: v("frame_warp"),
            texture_detail: v("texture_detail"),
            // The Maximum Quality set: Series X with vehicle textures at ultra.
            max_detail: console == Console::SeriesX && v("vehicle_texture_limit") == "ultra",
            card_budget_mb: None,
        }
    }

    fn set(&mut self, t: Trim) {
        match t.key {
            "console" => {
                self.console = Console::SeriesS;
                self.max_detail = false;
            }
            "frame_warp" => self.frame_warp = t.value.into(),
            "frame_generation" => self.frame_generation = t.value.into(),
            "upscaler_mode" => self.upscaler_mode = t.value.into(),
            "texture_detail" => self.texture_detail = t.value.into(),
            _ => {}
        }
    }
}

/// The trims tried, in order (vodka's list without the NVIDIA-only ones).
const TRIMS: &[Trim] = &[
    Trim {
        key: "frame_warp",
        value: "off",
    },
    Trim {
        key: "texture_detail",
        value: "1 level down",
    },
    Trim {
        key: "texture_detail",
        value: "2 levels down",
    },
    Trim {
        key: "frame_generation",
        value: "off",
    },
    Trim {
        key: "upscaler_mode",
        value: "performance",
    },
    Trim {
        key: "console",
        value: "series-s",
    },
];

/// The render scale of an upscaler mode, as a fraction of the output side.
fn scale(mode: &str) -> Option<f64> {
    Some(match mode {
        "ultra performance" => 1.0 / 3.0,
        "performance" => 0.5,
        "balanced" => 0.58,
        "quality" => 2.0 / 3.0,
        "ultra quality" => 0.77,
        "native" => 1.0,
        _ => return None,
    })
}

/// The output size the engine renders to (`default`: the largest auto size
/// that fits the display at its own aspect, capped by the console).
fn output(p: &Picture, hw: &Hardware) -> (u32, u32) {
    if let Some((w, h)) = p.resolution.split_once('x')
        && let (Ok(w), Ok(h)) = (w.trim().parse::<u32>(), h.trim().parse::<u32>())
        && (1..=65535).contains(&w)
        && (1..=65535).contains(&h)
    {
        return (w, h);
    }
    let x = p.console == Console::SeriesX;
    let Some(d) = hw.display.filter(|d| d.width > 0 && d.height > 0) else {
        return if x { (3840, 2160) } else { (1920, 1080) };
    };
    let cap = if x { 3840 * 2400 } else { 2560 * 1440 };
    let mut largest = None;
    for &(w, h) in AUTO_SIZES {
        if w > d.width || h > d.height || w * h > cap {
            continue;
        }
        if w * d.height == h * d.width {
            return (w, h);
        }
        largest.get_or_insert((w, h));
    }
    largest.unwrap_or((1280, 720))
}

fn measure(hw: &Hardware, p: &Picture) -> Fit {
    let total = (hw.vram.unwrap_or(0) as f64 / (1u64 << 20) as f64).round() as u64;
    let reserve = (total * RESERVE_PERCENT / 100).clamp(RESERVE_MIN, RESERVE_MAX);
    let mut budget = total.saturating_sub(reserve) as i64;
    if let Some(cap) = p.card_budget_mb.filter(|c| *c > 0)
        && total > 0
    {
        budget = budget.min(cap);
    }
    let tier = usize::from(budget >= SPLIT as i64);
    let x = p.console == Console::SeriesX;
    let nvidia = hw.gpu_vendor == GpuVendor::Nvidia;
    let amd = hw.gpu_vendor == GpuVendor::Amd;
    // `off` is the title's own; anything else (the engine's pick too) upscales.
    let enabled = p.upscaler != "off";
    let default_mode = if x { "performance" } else { "quality" };
    let mut mode = p.upscaler_mode.as_str();
    // Series S takes native only through DLSS: the engine falls back to quality.
    if mode == "native" && !x && !(nvidia && matches!(p.upscaler.as_str(), "dlss" | "default")) {
        mode = "quality";
    }
    let s = if enabled { scale(mode) } else { None }
        .or_else(|| scale(default_mode))
        .unwrap_or(0.5);
    let (w, h) = output(p, hw);
    let out = f64::from(w) * f64::from(h) / 1e6;
    let delta = out - OUTPUT_PIXELS / 1e6;
    let output = ((delta * OUTPUT_RATE).round() as i64).clamp(OUTPUT_CLAMP.0, OUTPUT_CLAMP.1);
    let internal = (((out * s * s - INTERNAL_PIXELS / 1e6) * INTERNAL_RATE).round() as i64)
        .clamp(INTERNAL_CLAMP.0, INTERNAL_CLAMP.1);
    let mut base = if x { SERIES_X } else { SERIES_S }[tier] + output.min(0) + internal.min(0);
    if amd {
        base += AMD[tier];
    }
    match p.texture_detail.as_str() {
        "1 level down" => base -= TEXTURE_ONE[tier],
        "2 levels down" => base -= TEXTURE_TWO[tier],
        _ => {}
    }
    let mut segments = Vec::new();
    let mut estimate = 0;
    let mut add = |id: &'static str, mb: i64| {
        if mb > 0 {
            estimate += mb;
            segments.push(Segment { id, mb });
        }
    };
    add(
        if x {
            "vram.seg.series_x"
        } else {
            "vram.seg.series_s"
        },
        base,
    );
    if p.max_detail && x {
        add("vram.seg.max_detail", PRO[tier]);
    }
    add("vram.seg.resolution", output);
    add("vram.seg.upscaler_mode", internal);
    let extra = ((delta * FEATURE_RATE).round() as i64).max(0);
    // The native program's own generator: DLSS on NVIDIA, else FSR.
    let generator = match p.frame_generator.as_str() {
        "default" if nvidia => "dlss",
        "default" => "fsr",
        g => g,
    };
    // A DLSS generator on another card falls back to FSR at 2x at most.
    let fallback = !nvidia && generator == "dlss";
    let n = match p.frame_generation.as_str() {
        "2x" => Some(0),
        "3x" | "4x" | "5x" | "6x" if fallback => Some(0),
        "3x" => Some(1),
        // 5x and 6x as the largest the model knows.
        "4x" | "5x" | "6x" => Some(2),
        _ => None,
    };
    let fg = if enabled {
        n.map(|i| FG[i]).unwrap_or(0)
    } else {
        0
    };
    let alternate = fallback || matches!(generator, "fsr" | "xess");
    if fg > 0 {
        add(
            "vram.seg.frame_generation",
            fg + if alternate { ALTERNATE_GENERATOR } else { 0 } + extra,
        );
    }
    if nvidia && enabled && p.frame_warp == "on" && (fg == 0 || !alternate) {
        let warp = if fg > 0 { WARP_WITH_FG } else { WARP };
        add(
            "vram.seg.frame_warp",
            warp + ((delta * WARP_RATE).round() as i64).max(0),
        );
    }
    let over = budget > 0 && estimate >= budget + OVER;
    let tight = budget > 0 && estimate + (budget / MARGIN_DIVISOR).max(MARGIN_MIN) >= budget;
    Fit {
        verdict: if over {
            Verdict::Over
        } else if tight {
            Verdict::Tight
        } else {
            Verdict::Fits
        },
        estimate_mb: estimate,
        budget_mb: budget,
        total_mb: total as i64,
        segments,
        trims: Vec::new(),
    }
}

/// Which trims a fit can take: the parts it is made of, and textures.
fn flagged(fit: &Fit, p: &Picture, key: &str) -> bool {
    let seg = |id: &str| fit.segments.iter().any(|s| s.id == id);
    match key {
        "texture_detail" => p.texture_detail != "2 levels down",
        "console" => p.console == Console::SeriesX,
        "frame_warp" => seg("vram.seg.frame_warp"),
        "frame_generation" => seg("vram.seg.frame_generation"),
        "upscaler_mode" => seg("vram.seg.upscaler_mode"),
        _ => false,
    }
}

/// The native program's `card_budget` row word as MB (`""`/`default`: none).
pub fn card_budget_of(word: &str) -> Option<i64> {
    word.trim().parse::<i64>().ok().filter(|mb| *mb > 0)
}

/// A card of 8 GB or less: the cap that fits it (the largest of the
/// native row's caps below the card's memory less its reserve), offered as
/// a hint only. `None` for a larger card, an unknown one, or one whose cap
/// is already set.
pub fn small_card_cap(hw: &Hardware, set: Option<i64>) -> Option<i64> {
    let total = (hw.vram? as f64 / (1u64 << 20) as f64).round() as i64;
    if total <= 0 || total > 8 * 1024 || set.is_some() {
        return None;
    }
    let room = total
        - (total * RESERVE_PERCENT as i64 / 100).clamp(RESERVE_MIN as i64, RESERVE_MAX as i64);
    [4096, 6144, 8192].into_iter().rev().find(|c| *c <= room)
}

/// The estimate for this picture on this card, with the trims that bring
/// it back in when it does not fit (none when the card's memory is not
/// known).
pub fn fit(hw: &Hardware, p: &Picture) -> Fit {
    let mut fit = measure(hw, p);
    let mut now = p.clone();
    let mut current = fit.clone();
    // Tight takes trims too (vodka's only trim when over): the advice says
    // what would give room, the player decides.
    for &t in TRIMS {
        if current.verdict == Verdict::Fits {
            break;
        }
        if !flagged(&current, &now, t.key) {
            continue;
        }
        if t.key == "texture_detail" && now.texture_detail == t.value {
            continue;
        }
        let mut next_picture = now.clone();
        next_picture.set(t);
        let next = measure(hw, &next_picture);
        if next.estimate_mb >= current.estimate_mb {
            continue;
        }
        fit.trims.push(t);
        now = next_picture;
        current = next;
    }
    fit
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::presets::MAX_DETAIL;
    use crate::system::Display;

    fn card(vram_mb: u64, vendor: GpuVendor) -> Hardware {
        Hardware {
            gpu_vendor: vendor,
            vram: Some(vram_mb << 20),
            display: Some(Display {
                width: 1920,
                height: 1080,
                refresh_hz: Some(200),
                hdr: false,
            }),
            ..Default::default()
        }
    }

    fn picture(console: Console, ini: &str) -> Picture {
        Picture::read(console, &IniDoc::parse(ini))
    }

    const FAIR: &str = "[picture]\nupscaler = off\nframe_generation = off\ntexture_detail = full\n";

    #[test]
    fn the_programs_card_budget_caps_the_budget_and_small_cards_get_a_hint() {
        let hw = card(12272, GpuVendor::Amd);
        let mut p = picture(Console::SeriesX, FAIR);
        p.card_budget_mb = card_budget_of("8192");
        assert_eq!(fit(&hw, &p).budget_mb, 8192);
        assert_eq!(card_budget_of(""), None);
        assert_eq!(card_budget_of("default"), None);
        // Never above the card's own room.
        p.card_budget_mb = Some(16384);
        assert_eq!(fit(&hw, &p).budget_mb, 12272 - 1472);
        // A hint for 8 GB or less only, and only while no cap is set.
        assert_eq!(small_card_cap(&hw, None), None);
        let eight = card(8192, GpuVendor::Nvidia);
        assert_eq!(small_card_cap(&eight, None), Some(6144));
        assert_eq!(small_card_cap(&eight, Some(6144)), None);
        assert_eq!(
            small_card_cap(&card(6144, GpuVendor::Amd), None),
            Some(4096)
        );
    }

    #[test]
    fn a_12_gb_radeon_at_1080p_fits_every_console() {
        let hw = card(12272, GpuVendor::Amd);
        let s = fit(&hw, &picture(Console::SeriesS, FAIR));
        assert_eq!(s.budget_mb, 12272 - 1472);
        // Series S: 6150 + 120 (Radeon) - 35 (title's own at 2/3 size).
        assert_eq!(s.verdict, Verdict::Fits, "{s:?}");
        let mut doc = IniDoc::parse(FAIR);
        for (k, v, _) in MAX_DETAIL {
            doc.set("untested", k, v);
        }
        let max = fit(&hw, &Picture::read(Console::SeriesX, &doc));
        assert!(max.segments.iter().any(|s| s.id == "vram.seg.max_detail"));
        assert_eq!(max.verdict, Verdict::Fits, "{max:?}");
        assert!(max.trims.is_empty());
    }

    #[test]
    fn an_8_gb_card_at_4k_with_frame_generation_is_over_and_trims() {
        let hw = card(8176, GpuVendor::Nvidia);
        let p = picture(
            Console::SeriesX,
            "[picture]\nresolution = 3840x2160\nupscaler = dlss\nupscaler_mode = quality\nframe_generation = 2x\nframe_warp = on\ntexture_detail = full\n",
        );
        let f = fit(&hw, &p);
        assert_eq!(f.verdict, Verdict::Over, "{f:?}");
        assert!(f.budget_mb < SPLIT as i64);
        assert_eq!(
            f.trims.first(),
            Some(&Trim {
                key: "frame_warp",
                value: "off"
            })
        );
        assert!(f.trims.len() >= 3, "{:?}", f.trims);
        // Advice only: the picture asked about is unchanged.
        assert_eq!(p.frame_warp, "on");
    }

    #[test]
    fn the_programs_default_rows_are_its_own_values() {
        let hw = card(12272, GpuVendor::Amd);
        // A fresh file: `default` is the title's own upscaler and no frame generation.
        let fresh = Picture::read(Console::SeriesS, &IniDoc::default());
        assert_eq!(
            (fresh.upscaler.as_str(), fresh.frame_generation.as_str()),
            ("off", "off")
        );
        let fair = fit(&hw, &picture(Console::SeriesS, FAIR));
        assert_eq!(fit(&hw, &fresh).estimate_mb, fair.estimate_mb);
        // Its own generator on a Radeon is FSR's: the alternate generator's memory.
        let doc = IniDoc::parse("[picture]\nupscaler = fsr\nframe_generation = 2x\n");
        let own = fit(&hw, &Picture::read(Console::SeriesS, &doc));
        let doc = IniDoc::parse(
            "[picture]\nupscaler = fsr\nframe_generation = 2x\nframe_generator = fsr\n",
        );
        let fsr = fit(&hw, &Picture::read(Console::SeriesS, &doc));
        assert_eq!(own.estimate_mb, fsr.estimate_mb);
    }

    #[test]
    fn an_unknown_card_has_no_verdict_to_act_on() {
        let f = fit(&Hardware::default(), &picture(Console::SeriesX, FAIR));
        assert_eq!(f.verdict, Verdict::Fits);
        assert!(f.trims.is_empty() && f.budget_mb == 0);
        // The reserve is held between its bounds.
        let big = measure(
            &card(24 * 1024, GpuVendor::Nvidia),
            &picture(Console::SeriesX, FAIR),
        );
        assert_eq!(big.budget_mb, 24 * 1024 - 1600);
    }
}
