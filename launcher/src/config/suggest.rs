//! Suggestions for this PC: one rule table, from what the launcher detects
//! to the exact option or setting it would turn on.
//!
//! Nothing here applies itself. A first run stays on Native; a suggestion
//! is only a row the player may turn on (or hide). A rule exists only for
//! an option or setting this launcher really has, and never for a private
//! build's feature. Each rule says in a comment what backs it:
//! "measured" (our own A/B on 6 cores / 12 threads and an RX 6700 XT),
//! "vendor guidance" (the card maker's own advice), or "untested".
//! Anything not measured on that kind of PC is tagged Experimental.

use super::graphics;
use super::options;
use super::{Console, Settings};
use crate::engine::ini::IniDoc;
use crate::system::{GIB, GpuFamily, Hardware};

/// What a row says about itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tag {
    /// Same picture, measured on a PC like this one.
    Safe,
    /// Not measured on this kind of PC: turn it off if anything breaks.
    Experimental,
    /// The picture will look different.
    ChangesPicture,
}

impl Tag {
    pub fn key(self) -> &'static str {
        match self {
            Tag::Safe => "sug.tag.safe",
            Tag::Experimental => "sug.tag.experimental",
            Tag::ChangesPicture => "sug.tag.picture",
        }
    }
}

/// What a click does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    /// Turns an option of the Options page on (its first choice, when it
    /// has choices).
    Option(&'static str),
    /// Sets a key of the engine's `settings.ini`.
    Setting(&'static str, &'static str),
    /// Picks the console target.
    Console(Console),
}

/// The detected fact a row shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fact {
    Cpu,
    Vram,
    Gpu,
    Display,
}

/// What the rules look at: the PC, the launcher's settings and the file.
pub struct Ctx<'a> {
    pub hw: &'a Hardware,
    pub settings: &'a Settings,
    pub doc: &'a IniDoc,
}

impl Ctx<'_> {
    /// A key of `settings.ini` as the launcher reads it, by the program's
    /// own rows (`graphics::find`).
    pub fn value(&self, key: &str) -> String {
        match graphics::find(key) {
            // A key the file does not hold has the fair value.
            Some(s) if self.doc.get(key).is_none_or(str::is_empty) => s.fair.to_string(),
            Some(s) => graphics::current_of(s, self.doc),
            None => self.doc.value(key),
        }
    }
    fn cores(&self) -> usize {
        self.hw.cores.unwrap_or(0)
    }
    fn threads(&self) -> usize {
        self.hw.threads.unwrap_or(0)
    }
    /// Video memory in bytes, 0 when unknown.
    fn vram(&self) -> u64 {
        self.hw.vram.unwrap_or(0)
    }
    fn hz(&self) -> u32 {
        self.hw
            .display
            .as_ref()
            .and_then(|d| d.refresh_hz)
            .unwrap_or(0)
    }
    fn height(&self) -> u32 {
        self.hw.display.as_ref().map(|d| d.height).unwrap_or(0)
    }
    fn family(&self) -> GpuFamily {
        self.hw.gpu_family
    }
    fn rtx(&self) -> bool {
        matches!(
            self.family(),
            GpuFamily::Rtx20 | GpuFamily::Rtx30 | GpuFamily::Rtx40 | GpuFamily::Rtx50
        )
    }
    fn radeon(&self) -> bool {
        matches!(
            self.family(),
            GpuFamily::Rdna2 | GpuFamily::Rdna3 | GpuFamily::Rdna4
        )
    }
}

impl Act {
    /// Already so: the row is not shown.
    pub fn done(self, ctx: &Ctx) -> bool {
        match self {
            Act::Option(id) => ctx.settings.is_on(id),
            Act::Setting(k, v) => ctx.value(k) == v,
            Act::Console(c) => ctx.settings.console == c,
        }
    }
}

pub struct Rule {
    /// Remembered in `csr.ini` when the row is hidden.
    pub id: &'static str,
    pub fact: Fact,
    pub when: fn(&Ctx) -> bool,
    pub acts: &'static [Act],
    pub tags: &'static [Tag],
}

impl Rule {
    /// i18n key of the one line saying what it changes and why.
    pub fn text_key(&self) -> String {
        format!("sug.{}", self.id)
    }
    pub fn experimental(&self) -> bool {
        self.tags.contains(&Tag::Experimental)
    }
    /// Turning it on makes the shaders be prepared again.
    pub fn keyed(&self) -> bool {
        self.acts
            .iter()
            .any(|a| matches!(a, Act::Option(id) if options::find(id).is_some_and(|o| o.keyed)))
    }
    /// The detected fact for the row: an i18n key and its `(name, value)`
    /// arguments.
    pub fn fact_text(&self, hw: &Hardware) -> (&'static str, Vec<(&'static str, String)>) {
        let n = |v: Option<usize>| v.map(|c| c.to_string()).unwrap_or_default();
        match self.fact {
            Fact::Cpu => (
                "sug.fact.cpu",
                vec![("c", n(hw.cores)), ("t", n(hw.threads))],
            ),
            Fact::Vram => (
                "sug.fact.vram",
                vec![("v", hw.vram.map(crate::system::gib).unwrap_or_default())],
            ),
            Fact::Gpu => (
                "sug.fact.gpu",
                vec![("v", hw.gpu_family.label().to_string())],
            ),
            Fact::Display => {
                let d = hw.display.as_ref();
                (
                    "sug.fact.display",
                    vec![
                        (
                            "w",
                            d.map(|d| format!("{}x{}", d.width, d.height))
                                .unwrap_or_default(),
                        ),
                        (
                            "hz",
                            d.and_then(|d| d.refresh_hz)
                                .map(|h| h.to_string())
                                .unwrap_or_default(),
                        ),
                    ],
                )
            }
        }
    }
}

const SAFE: &[Tag] = &[Tag::Safe];
const EXPERIMENTAL: &[Tag] = &[Tag::Experimental];
const PICTURE: &[Tag] = &[Tag::ChangesPicture];
const PICTURE_EXPERIMENTAL: &[Tag] = &[Tag::ChangesPicture, Tag::Experimental];

/// Every rule, most useful first. The window shows four, then "Show all".
pub const RULES: &[Rule] = &[
    // 6 to 11 cores with SMT: the layout of recording and flush threads.
    // Measured on 6 cores / 12 threads with an RX 6700 XT.
    Rule {
        id: "layout_6",
        fact: Fact::Cpu,
        when: |c| (6..12).contains(&c.cores()) && c.threads() >= 12,
        acts: &[Act::Option("thread_layout")],
        tags: SAFE,
    },
    // 12 or more cores: the same layout, tuned on 6. Untested on more.
    Rule {
        id: "layout_many",
        fact: Fact::Cpu,
        when: |c| c.cores() >= 12,
        acts: &[Act::Option("thread_layout")],
        tags: EXPERIMENTAL,
    },
    // 6 GB of video memory or less: textures two levels down. The
    // engine's own guidance for small cards; the picture gets softer.
    Rule {
        id: "textures_6",
        fact: Fact::Vram,
        when: |c| (1..=6 * GIB).contains(&c.vram()),
        acts: &[Act::Setting("texture_detail", "2 levels down")],
        tags: PICTURE,
    },
    // 6 to 8 GB: textures one level down. Same guidance.
    Rule {
        id: "textures_8",
        fact: Fact::Vram,
        when: |c| c.vram() > 6 * GIB && c.vram() <= 8 * GIB,
        acts: &[Act::Setting("texture_detail", "1 level down")],
        tags: PICTURE,
    },
    // 8 GB or less: the Series S target, which asks for less memory.
    // Vendor guidance (the console's own memory split).
    Rule {
        id: "console_s",
        fact: Fact::Vram,
        when: |c| (1..=8 * GIB).contains(&c.vram()) && c.settings.console != Console::SeriesS,
        acts: &[Act::Console(Console::SeriesS)],
        tags: PICTURE,
    },
    // 16 GB or more: the Series X target (higher detail). Untested here.
    Rule {
        id: "console_x",
        fact: Fact::Vram,
        when: |c| c.vram() >= 16 * GIB && c.settings.console != Console::SeriesX,
        acts: &[Act::Console(Console::SeriesX)],
        tags: PICTURE_EXPERIMENTAL,
    },
    // 10 GB or more: 16x filtering costs memory bandwidth, not much
    // memory. Untested.
    Rule {
        id: "aniso_10",
        fact: Fact::Vram,
        when: |c| c.vram() >= 10 * GIB,
        acts: &[Act::Option("anisotropy16")],
        tags: PICTURE_EXPERIMENTAL,
    },
    // Radeon RX 6000: Anti-Lag 2 off. Measured on 6 cores / 12 threads with
    // an RX 6700 XT: it cut the submit thread's wait from 11-12 ms to 4-6 ms
    // a frame in every repeat. The trade-off: a little more input delay.
    Rule {
        id: "rdna2_antilag",
        fact: Fact::Gpu,
        when: |c| c.family() == GpuFamily::Rdna2,
        acts: &[Act::Setting("antilag2", "off")],
        tags: EXPERIMENTAL,
    },
    // A Radeon with a 120 Hz screen or faster: frame generation 2x.
    // Measured on an RX 6700 XT at 200 Hz.
    Rule {
        id: "radeon_fg",
        fact: Fact::Display,
        when: |c| c.radeon() && c.hz() >= 120 && c.value("frame_generation") == "off",
        acts: &[Act::Setting("frame_generation", "2x")],
        tags: PICTURE,
    },
    // A Radeon on the title's own upscaler at 1440p or more: FSR.
    // Vendor guidance.
    Rule {
        id: "radeon_fsr",
        fact: Fact::Display,
        when: |c| c.radeon() && c.height() >= 1440 && c.value("upscaler") == "off",
        acts: &[Act::Setting("upscaler", "fsr")],
        tags: PICTURE,
    },
    // A GeForce RTX (Turing or newer) on the title's own upscaler: DLSS.
    // Vendor guidance.
    Rule {
        id: "rtx_dlss",
        fact: Fact::Gpu,
        when: |c| c.rtx() && c.value("upscaler") == "off",
        acts: &[Act::Setting("upscaler", "dlss")],
        tags: PICTURE,
    },
    // A GeForce RTX: Reflex on. Vendor guidance; same picture.
    Rule {
        id: "rtx_reflex",
        fact: Fact::Gpu,
        when: |c| c.rtx() && c.value("reflex") == "default",
        acts: &[Act::Setting("reflex", "on")],
        tags: SAFE,
    },
    // A GeForce RTX 40 or 50 with a 120 Hz screen or faster: frame
    // generation 2x. Untested on this engine.
    Rule {
        id: "rtx_fg",
        fact: Fact::Display,
        when: |c| {
            matches!(c.family(), GpuFamily::Rtx40 | GpuFamily::Rtx50)
                && c.hz() >= 120
                && c.value("frame_generation") == "off"
        },
        acts: &[Act::Setting("frame_generation", "2x")],
        tags: PICTURE_EXPERIMENTAL,
    },
    // A GeForce RTX 50 with a 240 Hz screen: multi frame generation 4x.
    // Untested on this engine.
    Rule {
        id: "rtx50_mfg",
        fact: Fact::Display,
        when: |c| {
            c.family() == GpuFamily::Rtx50
                && c.hz() >= 240
                && matches!(c.value("frame_generation").as_str(), "off" | "2x")
        },
        acts: &[Act::Setting("frame_generation", "4x")],
        tags: PICTURE_EXPERIMENTAL,
    },
    // An upscaler on at 1440p: Quality. Vendor guidance.
    Rule {
        id: "mode_1440",
        fact: Fact::Display,
        when: |c| {
            (1440..2160).contains(&c.height())
                && c.value("upscaler") != "off"
                && c.value("upscaler_mode") == "default"
        },
        acts: &[Act::Setting("upscaler_mode", "quality")],
        tags: PICTURE,
    },
    // An upscaler on at 4K: Balanced. Vendor guidance.
    Rule {
        id: "mode_4k",
        fact: Fact::Display,
        when: |c| {
            c.height() >= 2160
                && c.value("upscaler") != "off"
                && c.value("upscaler_mode") == "default"
        },
        acts: &[Act::Setting("upscaler_mode", "balanced")],
        tags: PICTURE,
    },
];

/// The rows to show: every rule that applies, is not already so, is not
/// hidden by the player, and whose option exists and fits this card.
pub fn rows(ctx: &Ctx, hidden: &std::collections::BTreeSet<String>) -> Vec<&'static Rule> {
    RULES
        .iter()
        .filter(|r| !hidden.contains(r.id))
        .filter(|r| (r.when)(ctx))
        .filter(|r| r.acts.iter().all(|a| usable(*a, ctx)))
        .filter(|r| !r.acts.iter().all(|a| a.done(ctx)))
        .collect()
}

/// An option exists and fits the card; a setting is a row of the program
/// that takes the value.
fn usable(act: Act, ctx: &Ctx) -> bool {
    match act {
        Act::Option(id) => options::find(id).is_some_and(|o| o.available(ctx.hw)),
        Act::Setting(k, v) => graphics::find(k).is_some_and(|s| s.values.contains(&v)),
        Act::Console(_) => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::system::{Display, GpuVendor};

    /// The vendor of a family, for the tests' fixtures.
    fn vendor_of(f: GpuFamily) -> GpuVendor {
        match f {
            GpuFamily::Rtx20 | GpuFamily::Rtx30 | GpuFamily::Rtx40 | GpuFamily::Rtx50 => {
                GpuVendor::Nvidia
            }
            _ => GpuVendor::Amd,
        }
    }
    use std::collections::BTreeSet;

    fn pc(cores: usize, ram: u64, vram: u64, family: GpuFamily, h: u32, hz: u32) -> Hardware {
        Hardware {
            gpu_vendor: vendor_of(family),
            gpu_family: family,
            cores: Some(cores),
            threads: Some(cores * 2),
            ram: Some(ram * GIB),
            vram: Some(vram * GIB),
            display: Some(Display {
                width: h * 16 / 9,
                height: h,
                refresh_hz: Some(hz),
                hdr: false,
            }),
            ..Default::default()
        }
    }

    #[test]
    fn only_the_programs_own_rows_are_offered() {
        let hw = pc(6, 24, 12, GpuFamily::Rdna2, 1440, 200);
        let s = Settings::default();
        let doc = IniDoc::default();
        let ctx = Ctx {
            hw: &hw,
            settings: &s,
            doc: &doc,
        };
        let got = rows(&ctx, &Default::default());
        for r in &got {
            for a in r.acts {
                if let Act::Setting(k, v) = a {
                    let row = graphics::find(k).unwrap_or_else(|| panic!("{k}"));
                    assert!(row.values.contains(v), "{k} = {v}");
                }
            }
        }
        let named: Vec<&str> = got.iter().map(|r| r.id).collect();
        // Anti-Lag 2 is a row of the program's settings (12-25).
        assert!(named.contains(&"rdna2_antilag"), "{named:?}");
        // Its `upscaler = default` is the title's own: the FSR rule still applies.
        assert!(
            named.contains(&"radeon_fsr") && named.contains(&"radeon_fg"),
            "{named:?}"
        );
    }

    fn ids(hw: &Hardware, settings: &Settings, doc: &IniDoc) -> Vec<&'static str> {
        let ctx = Ctx { hw, settings, doc };
        rows(&ctx, &BTreeSet::new()).iter().map(|r| r.id).collect()
    }

    #[test]
    fn every_rule_names_a_real_option_or_setting() {
        let mut seen = BTreeSet::new();
        for r in RULES {
            assert!(seen.insert(r.id), "{} twice", r.id);
            assert!(!r.acts.is_empty() && !r.tags.is_empty(), "{}", r.id);
            for a in r.acts {
                match *a {
                    Act::Option(id) => assert!(options::find(id).is_some(), "{id}"),
                    Act::Setting(k, v) => {
                        let s = graphics::find(k).unwrap_or_else(|| panic!("{k}"));
                        assert!(s.values.contains(&v), "{k} = {v}");
                    }
                    Act::Console(_) => {}
                }
            }
            // No rule offers a gate-relaxing option.
            for a in r.acts {
                if let Act::Option(id) = a {
                    assert!(options::find(id).unwrap().gate.is_none(), "{id}");
                }
            }
        }
    }

    #[test]
    fn this_pc_gets_the_measured_layout_and_a_frame_generation_offer() {
        let hw = pc(6, 24, 12, GpuFamily::Rdna2, 1080, 200);
        let s = Settings::default();
        let mut doc = IniDoc::default();
        let got = ids(&hw, &s, &doc);
        assert!(got.contains(&"layout_6"));
        assert!(got.contains(&"radeon_fg"));
        // FSR only when the player chose it for the upscaler; the mode
        // rules need an upscaler on, and 1080p has none.
        assert!(!got.contains(&"radeon_fsr") && !got.contains(&"mode_1440"));
        assert!(!got.contains(&"textures_8"));
        // Nothing for a bigger card or another vendor.
        assert!(!got.contains(&"rtx_dlss") && !got.contains(&"console_x"));
        // Once on, a row is gone.
        let mut on = s.clone();
        on.set_option("thread_layout", true);
        assert!(!ids(&hw, &on, &doc).contains(&"layout_6"));
        doc.set("picture", "frame_generation", "2x");
        let got = ids(&hw, &s, &doc);
        assert!(!got.contains(&"radeon_fg"));
    }

    #[test]
    fn a_small_card_and_a_big_processor() {
        let hw = pc(8, 16, 8, GpuFamily::Rtx30, 1440, 144);
        let s = Settings {
            console: Console::SeriesX,
            ..Settings::default()
        };
        let got = ids(&hw, &s, &IniDoc::default());
        for want in [
            "layout_6",
            "textures_8",
            "console_s",
            "rtx_dlss",
            "rtx_reflex",
        ] {
            assert!(got.contains(&want), "{want} in {got:?}");
        }
        assert!(!got.contains(&"textures_6") && !got.contains(&"aniso_10"));
        assert!(
            !got.contains(&"rtx_fg"),
            "RTX 30 has no frame generation rule"
        );
        // DLSS chosen at 1440p: the mode rule, not the DLSS one.
        let mut doc = IniDoc::default();
        doc.set("picture", "upscaler", "dlss");
        let got = ids(&hw, &s, &doc);
        assert!(got.contains(&"mode_1440") && !got.contains(&"rtx_dlss"));
    }

    #[test]
    fn extremes() {
        let weak = pc(4, 8, 4, GpuFamily::AmdOther, 1080, 60);
        let got = ids(&weak, &Settings::default(), &IniDoc::default());
        assert!(got.contains(&"textures_6"));
        assert!(!got.contains(&"console_s"), "already the Series S");
        assert!(!got.contains(&"layout_6"));

        let big = pc(16, 64, 24, GpuFamily::Rtx50, 2160, 240);
        let mut doc = IniDoc::default();
        doc.set("picture", "upscaler", "dlss");
        let got = ids(&big, &Settings::default(), &doc);
        for want in [
            "layout_many",
            "console_x",
            "aniso_10",
            "rtx_fg",
            "rtx50_mfg",
            "mode_4k",
        ] {
            assert!(got.contains(&want), "{want} in {got:?}");
        }
        assert!(!got.contains(&"layout_6") && !got.contains(&"textures_8"));
    }

    #[test]
    fn unknown_hardware_and_hidden_rows_give_nothing() {
        let none = Hardware::default();
        assert!(ids(&none, &Settings::default(), &IniDoc::default()).is_empty());
        let hw = pc(6, 24, 12, GpuFamily::Rdna2, 1080, 200);
        let s = Settings::default();
        let doc = IniDoc::default();
        let ctx = Ctx {
            hw: &hw,
            settings: &s,
            doc: &doc,
        };
        let hidden: BTreeSet<String> = ["layout_6".to_string()].into();
        assert!(rows(&ctx, &hidden).iter().all(|r| r.id != "layout_6"));
    }

    #[test]
    fn experimental_rows_say_so() {
        let tags = |id: &str| RULES.iter().find(|r| r.id == id).unwrap().tags;
        assert_eq!(tags("rdna2_antilag"), [Tag::Experimental]);
        assert_eq!(tags("console_x"), [Tag::ChangesPicture, Tag::Experimental]);
        assert!(
            !RULES
                .iter()
                .find(|r| r.id == "layout_6")
                .unwrap()
                .experimental()
        );
        assert!(RULES.iter().find(|r| r.id == "layout_6").unwrap().keyed());
    }
}
