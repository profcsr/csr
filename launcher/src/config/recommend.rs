//! Recommended for this PC: the engine's own table (the F10 menu's
//! "Recommended for this PC", larp-hle `settings/recommend.rs` `propose`),
//! ported rule for rule so the launcher and F10 give the same choices for
//! the same PC. The tests hold the engine's cases: a rule changed on one
//! side only fails them.
//!
//! Pure: the same PC gives the same lines, and nothing is read or changed.
//! [`super::presets`] turns the lines into the Recommended preset.

use crate::system::{GpuFamily, GpuVendor, Hardware};

/// The card's own memory, as the table groups it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Tier {
    /// Under 6 GB.
    Small,
    Gb6,
    Gb8,
    /// 10 to 12 GB.
    Gb12,
    /// 16 GB and more.
    Gb16,
}

/// The tier of a card's memory in MiB. Drivers report a little under the
/// nominal size (an 8 GB card as 8031), so each bound is well under it.
pub const fn tier(vram_mb: u64) -> Tier {
    match vram_mb {
        0..5500 => Tier::Small,
        5500..7000 => Tier::Gb6,
        7000..9000 => Tier::Gb8,
        9000..13500 => Tier::Gb12,
        _ => Tier::Gb16,
    }
}

/// Where a line's key is kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    /// `settings.ini`.
    Settings,
    /// The engine menu's own file; here only `console` (the launcher's
    /// console choice) is the launcher's. The budgets stay the engine's.
    Menu,
}

/// When a line applies, by what is set now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Guard {
    Always,
    /// Only while a number of MiB above this is set.
    AboveMb(u64),
    /// Only while this value is set.
    Is(&'static str),
}

/// One recommended `key = value` and the text key of its reason.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Line {
    pub place: Place,
    pub key: &'static str,
    pub value: &'static str,
    pub guard: Guard,
    pub why: &'static str,
}

/// What a preset does not set itself: said, never done. (The engine also
/// reads NVIDIA's shader heap and the Steam Deck; the launcher does not, as
/// the engine with no heap read.)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Advice {
    NoRayTracing,
    Integrated,
    ArcA,
    ArcB,
    ThirdPartyFrameGeneration,
    OptiScalerOnAmd,
    AmdMenus,
    LowMemory,
    FewThreads,
}

impl Advice {
    pub const ALL: [Advice; 9] = [
        Advice::NoRayTracing,
        Advice::Integrated,
        Advice::ArcA,
        Advice::ArcB,
        Advice::ThirdPartyFrameGeneration,
        Advice::OptiScalerOnAmd,
        Advice::AmdMenus,
        Advice::LowMemory,
        Advice::FewThreads,
    ];
    pub fn key(self) -> &'static str {
        match self {
            Advice::NoRayTracing => "rec.advice.no_rt",
            Advice::Integrated => "rec.advice.igpu",
            Advice::ArcA => "rec.advice.arc_a",
            Advice::ArcB => "rec.advice.arc_b",
            Advice::ThirdPartyFrameGeneration => "rec.advice.fg_third_party",
            Advice::OptiScalerOnAmd => "rec.advice.optiscaler_amd",
            Advice::AmdMenus => "rec.advice.amd_menus",
            Advice::LowMemory => "rec.advice.ram16",
            Advice::FewThreads => "rec.advice.cpu",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Proposal {
    pub tier: Tier,
    pub lines: Vec<Line>,
    pub advice: Vec<Advice>,
}

impl Proposal {
    pub fn value(&self, key: &str) -> Option<&'static str> {
        self.lines.iter().find(|l| l.key == key).map(|l| l.value)
    }
}

/// Every reason text key a line may carry (checked by the i18n tests).
pub const WHY_KEYS: &[&str] = &[
    "rec.why.console_s",
    "rec.why.resolution_1080",
    "rec.why.resolution_1440",
    "rec.why.mode_balanced",
    "rec.why.mode_quality",
    "rec.why.tex_2",
    "rec.why.tex_1",
    "rec.why.fg_2x",
    "rec.why.stream_default",
    "rec.why.card_default",
    "rec.why.gi_high",
];

/// The card's memory in MiB, as the engine reads it (DXGI's dedicated
/// memory shifted down by 20).
pub fn vram_mb(hw: &Hardware) -> u64 {
    hw.vram.unwrap_or(0) >> 20
}

/// GiB of system memory: firmware keeps some back, so 16 GiB reads as
/// 15.9 and rounds up again (the engine's `ram_gb_of`).
pub fn ram_gb(hw: &Hardware) -> u64 {
    (hw.ram.unwrap_or(0) + (1 << 29)) >> 30
}

const fn line(
    place: Place,
    key: &'static str,
    value: &'static str,
    guard: Guard,
    why: &'static str,
) -> Line {
    Line {
        place,
        key,
        value,
        guard,
        why,
    }
}

/// The table: this PC to its recommended settings.
pub fn propose(hw: &Hardware) -> Proposal {
    use Guard::{AboveMb, Always, Is};
    use Place::{Menu, Settings};
    let family = hw.gpu_family;
    let vram = vram_mb(hw);
    let tier = tier(vram);
    let mut lines = Vec::new();
    let mut advice = Vec::new();
    // Cards the release builds do not run on get advice, and no settings.
    let unsupported = match family {
        GpuFamily::NvidiaOld | GpuFamily::AmdOther => {
            advice.push(if vram < 3000 {
                Advice::Integrated
            } else {
                Advice::NoRayTracing
            });
            true
        }
        GpuFamily::ArcA => {
            advice.push(Advice::ArcA);
            true
        }
        GpuFamily::IntelOther | GpuFamily::Unknown => {
            advice.push(Advice::Integrated);
            true
        }
        _ => false,
    };
    if !unsupported {
        if family == GpuFamily::ArcB {
            advice.push(Advice::ArcB);
        }
        // The console: Series S renders to 1080p with smaller pools.
        if tier <= Tier::Gb12 {
            lines.push(line(
                Menu,
                "console",
                "series-s",
                Always,
                "rec.why.console_s",
            ));
        }
        // The output size: 4K down on small cards, 1440p where the card and
        // the display carry it.
        let wide = hw
            .display
            .is_some_and(|d| d.height >= 1440 && d.width * 9 == d.height * 16);
        if tier <= Tier::Gb8 {
            lines.push(line(
                Settings,
                "resolution",
                "1920x1080",
                Is("3840x2160"),
                "rec.why.resolution_1080",
            ));
        } else if wide {
            lines.push(line(
                Settings,
                "resolution",
                "2560x1440",
                Always,
                "rec.why.resolution_1440",
            ));
        }
        // The upscaler's mode follows the card's memory.
        match tier {
            Tier::Gb8 => lines.push(line(
                Settings,
                "upscaler_mode",
                "balanced",
                Always,
                "rec.why.mode_balanced",
            )),
            Tier::Gb12 | Tier::Gb16 => lines.push(line(
                Settings,
                "upscaler_mode",
                "quality",
                Always,
                "rec.why.mode_quality",
            )),
            _ => {}
        }
        // Texture detail: memory on the card.
        match tier {
            Tier::Small | Tier::Gb6 => lines.push(line(
                Settings,
                "texture_detail",
                "2 levels down",
                Always,
                "rec.why.tex_2",
            )),
            Tier::Gb8 => lines.push(line(
                Settings,
                "texture_detail",
                "1 level down",
                Always,
                "rec.why.tex_1",
            )),
            _ => {}
        }
        // Frame generation, the built-in one, where the base rate carries it.
        if tier >= Tier::Gb12
            && matches!(
                family,
                GpuFamily::Rtx40
                    | GpuFamily::Rtx50
                    | GpuFamily::Rdna2
                    | GpuFamily::Rdna3
                    | GpuFamily::Rdna4
            )
        {
            lines.push(line(
                Settings,
                "frame_generation",
                "2x",
                Is("default"),
                "rec.why.fg_2x",
            ));
        }
        // The budgets: never above what the card has.
        if tier <= Tier::Gb8 {
            lines.push(line(
                Menu,
                "stream_budget",
                "default",
                Always,
                "rec.why.stream_default",
            ));
        } else {
            lines.push(line(
                Menu,
                "stream_budget",
                "default",
                AboveMb(vram / 2),
                "rec.why.stream_default",
            ));
        }
        if vram > 0 {
            lines.push(line(
                Menu,
                "card_budget",
                "default",
                AboveMb(vram),
                "rec.why.card_default",
            ));
        }
        if family == GpuFamily::Rdna4 {
            lines.push(line(
                Settings,
                "global_illumination_quality",
                "high",
                Is("ultra"),
                "rec.why.gi_high",
            ));
        }
        if matches!(family, GpuFamily::Rtx20 | GpuFamily::Rtx30) {
            advice.push(Advice::ThirdPartyFrameGeneration);
        }
        if hw.gpu_vendor == GpuVendor::Amd {
            advice.push(Advice::OptiScalerOnAmd);
            if tier >= Tier::Gb12 {
                advice.push(Advice::AmdMenus);
            }
        }
    }
    if (1..=16).contains(&ram_gb(hw)) {
        advice.push(Advice::LowMemory);
    }
    if (1..=8).contains(&hw.threads.unwrap_or(0)) {
        advice.push(Advice::FewThreads);
    }
    Proposal {
        tier,
        lines,
        advice,
    }
}

/// Whether a guarded line applies to `now` (the key's value now, `default`
/// when the file has none).
pub fn holds(guard: Guard, now: &str) -> bool {
    match guard {
        Guard::Always => true,
        Guard::AboveMb(mb) => now.parse::<u64>().is_ok_and(|n| n > mb),
        Guard::Is(v) => now.eq_ignore_ascii_case(v),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::system::{Display, GIB};

    /// The engine tests' PC: 32 GB, 16 threads, a 1440p display.
    fn pc(gpu: &str, vendor: GpuVendor, vram_mb: u64) -> Hardware {
        Hardware {
            gpu: Some(gpu.into()),
            gpu_vendor: vendor,
            gpu_family: GpuFamily::from_name(vendor, gpu),
            vram: Some(vram_mb << 20),
            ram: Some(32 * GIB),
            threads: Some(16),
            display: Some(Display {
                width: 2560,
                height: 1440,
                refresh_hz: Some(144),
                hdr: false,
            }),
            ..Default::default()
        }
    }

    use GpuVendor::{Amd, Intel, Nvidia};

    /// `(card, vendor, MiB, console, resolution, mode, textures, frame gen)`,
    /// each expected value taken from the engine's tests and table.
    type Case = (
        &'static str,
        GpuVendor,
        u64,
        Option<&'static str>,
        Option<&'static str>,
        Option<&'static str>,
        Option<&'static str>,
        Option<&'static str>,
    );
    const CASES: &[Case] = &[
        // 8 GB cards: Series S, balanced, one level down, no frame generation.
        (
            "NVIDIA GeForce RTX 4060",
            Nvidia,
            8188,
            Some("series-s"),
            Some("1920x1080"),
            Some("balanced"),
            Some("1 level down"),
            None,
        ),
        (
            "NVIDIA GeForce RTX 3070",
            Nvidia,
            8031,
            Some("series-s"),
            Some("1920x1080"),
            Some("balanced"),
            Some("1 level down"),
            None,
        ),
        (
            "AMD Radeon RX 6600 XT",
            Amd,
            8176,
            Some("series-s"),
            Some("1920x1080"),
            Some("balanced"),
            Some("1 level down"),
            None,
        ),
        // 6 GB: Series S and the coarsest textures, no mode.
        (
            "NVIDIA GeForce RTX 2060",
            Nvidia,
            5980,
            Some("series-s"),
            Some("1920x1080"),
            None,
            Some("2 levels down"),
            None,
        ),
        // 12 GB: Series S, quality, 1440p on a 1440p display, frame generation where built in.
        (
            "NVIDIA GeForce RTX 4070",
            Nvidia,
            12282,
            Some("series-s"),
            Some("2560x1440"),
            Some("quality"),
            None,
            Some("2x"),
        ),
        (
            "AMD Radeon RX 6700 XT",
            Amd,
            12272,
            Some("series-s"),
            Some("2560x1440"),
            Some("quality"),
            None,
            Some("2x"),
        ),
        (
            "NVIDIA GeForce RTX 3080",
            Nvidia,
            10053,
            Some("series-s"),
            Some("2560x1440"),
            Some("quality"),
            None,
            None,
        ),
        // 16 GB: the console kept, quality, frame generation.
        (
            "NVIDIA GeForce RTX 4080",
            Nvidia,
            16376,
            None,
            Some("2560x1440"),
            Some("quality"),
            None,
            Some("2x"),
        ),
        (
            "AMD Radeon RX 7800 XT",
            Amd,
            16368,
            None,
            Some("2560x1440"),
            Some("quality"),
            None,
            Some("2x"),
        ),
        (
            "AMD Radeon RX 9070 XT",
            Amd,
            16304,
            None,
            Some("2560x1440"),
            Some("quality"),
            None,
            Some("2x"),
        ),
        // Unsupported: nothing set.
        (
            "NVIDIA GeForce GTX 1660 SUPER",
            Nvidia,
            6144,
            None,
            None,
            None,
            None,
            None,
        ),
        (
            "Intel(R) Arc(TM) A770 Graphics",
            Intel,
            16256,
            None,
            None,
            None,
            None,
            None,
        ),
    ];

    #[test]
    fn the_engines_cases_give_the_engines_choices() {
        for &(gpu, vendor, mb, console, res, mode, tex, fg) in CASES {
            let p = propose(&pc(gpu, vendor, mb));
            assert_eq!(p.value("console"), console, "{gpu}: console");
            assert_eq!(p.value("resolution"), res, "{gpu}: resolution");
            assert_eq!(p.value("upscaler_mode"), mode, "{gpu}: mode");
            assert_eq!(p.value("texture_detail"), tex, "{gpu}: textures");
            assert_eq!(p.value("frame_generation"), fg, "{gpu}: frame generation");
        }
    }

    #[test]
    fn memory_tiers_take_what_drivers_report() {
        for (mb, t) in [
            (4096, Tier::Small),
            (5980, Tier::Gb6),
            (8031, Tier::Gb8),
            (8192, Tier::Gb8),
            (10053, Tier::Gb12),
            (11264, Tier::Gb12),
            (12282, Tier::Gb12),
            (16200, Tier::Gb16),
            (24576, Tier::Gb16),
        ] {
            assert_eq!(tier(mb), t, "{mb}");
        }
    }

    #[test]
    fn displays_and_guards_follow_the_engine() {
        // A 1080p display, an ultrawide one and one not known: the size is left alone.
        for display in [
            Some(Display {
                width: 1920,
                height: 1080,
                refresh_hz: Some(60),
                hdr: false,
            }),
            Some(Display {
                width: 3440,
                height: 1440,
                refresh_hz: Some(165),
                hdr: false,
            }),
            None,
        ] {
            let mut hw = pc("NVIDIA GeForce RTX 4070", Nvidia, 12282);
            hw.display = display;
            assert_eq!(propose(&hw).value("resolution"), None, "{display:?}");
        }
        let p = propose(&pc("NVIDIA GeForce RTX 4060", Nvidia, 8188));
        let res = p.lines.iter().find(|l| l.key == "resolution").unwrap();
        assert_eq!(res.guard, Guard::Is("3840x2160"), "only 4K is taken down");
        let fg = propose(&pc("AMD Radeon RX 6700 XT", Amd, 12272));
        let fg = fg
            .lines
            .iter()
            .find(|l| l.key == "frame_generation")
            .unwrap();
        assert_eq!(
            fg.guard,
            Guard::Is("default"),
            "a set value is the player's"
        );
        assert!(holds(Guard::AboveMb(4000), "7000") && !holds(Guard::AboveMb(4000), "4000"));
        // RX 9000: ultra GI goes to high.
        let r9 = propose(&pc("AMD Radeon RX 9070 XT", Amd, 16304));
        assert_eq!(r9.value("global_illumination_quality"), Some("high"));
        // Every line's value is a budget reset or a key the launcher knows.
        for &(gpu, vendor, mb, ..) in CASES {
            for l in propose(&pc(gpu, vendor, mb)).lines {
                assert!(WHY_KEYS.contains(&l.why), "{}", l.why);
                if l.key.ends_with("_budget") {
                    assert_eq!(l.value, "default", "{gpu}");
                }
            }
        }
    }

    #[test]
    fn advice_follows_the_engine() {
        let rtx30 = propose(&pc("NVIDIA GeForce RTX 3070", Nvidia, 8031));
        assert!(rtx30.advice.contains(&Advice::ThirdPartyFrameGeneration));
        let amd = propose(&pc("AMD Radeon RX 6700 XT", Amd, 12272));
        assert_eq!(amd.advice, [Advice::OptiScalerOnAmd, Advice::AmdMenus]);
        let gtx = propose(&pc("NVIDIA GeForce GTX 1660 SUPER", Nvidia, 6144));
        assert_eq!(gtx.advice, [Advice::NoRayTracing]);
        assert!(gtx.lines.is_empty());
        let igpu = propose(&pc("AMD Radeon(TM) Graphics", Amd, 512));
        assert_eq!(igpu.advice, [Advice::Integrated]);
        let mut small = pc("AMD Radeon RX 6700 XT", Amd, 12272);
        small.ram = Some(16 * GIB - (100 << 20));
        small.threads = Some(8);
        let p = propose(&small);
        assert!(p.advice.contains(&Advice::LowMemory) && p.advice.contains(&Advice::FewThreads));
    }
}
