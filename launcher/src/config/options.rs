//! The engine switches the launcher offers, in tiers.
//!
//! **Base** (never a toggle): what every start gets: the declared console
//! preset, and the six integrity gates, which are the program's own
//! defaults (nothing to set).
//!
//! **Opt-in** options are all off in a fresh config. An option that is off
//! sets *nothing*: its variables are left unset (never `0`), so the
//! engine's default and its shader-cache identity stay as they are. Each
//! option says what it costs: nothing but tuning, the picture, a gate, or
//! that it is an unproven shortcut.

use crate::system::{GpuFamily, GpuVendor, Hardware};

/// What turning an option on costs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Tier {
    /// Same picture, every gate kept: CPU, streaming, pacing.
    SafeTuning,
    /// Changes what the picture looks like (above or below the console's).
    ChangesPicture,
    /// Gives up one of the integrity gates for speed or fewer long frames.
    RelaxesGate,
    /// An unproven shortcut (shader math, work assumed to be skippable).
    Experimental,
}

impl Tier {
    pub const ALL: [Tier; 4] = [
        Tier::SafeTuning,
        Tier::ChangesPicture,
        Tier::RelaxesGate,
        Tier::Experimental,
    ];

    /// i18n key stem: `tier.<x>` (name), `tier.<x>.desc`, `tier.<x>.badge`.
    pub fn key(self) -> &'static str {
        match self {
            Tier::SafeTuning => "tier.safe",
            Tier::ChangesPicture => "tier.picture",
            Tier::RelaxesGate => "tier.gate",
            Tier::Experimental => "tier.experimental",
        }
    }
}

/// The integrity gates of the fair test.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gate {
    /// Every draw waits for its pipeline.
    G1,
    /// Ray-tracing structures are built before rays use them.
    G2,
    /// No GPU wait is passed over at present.
    G3,
    /// Shader loops and mesh dispatches run in full.
    G4,
    /// Frame generation is counted from receipts: real, generated and
    /// dropped pictures, each said.
    G5,
    /// The defaults are the declared console preset.
    G6,
}

impl Gate {
    pub const ALL: [Gate; 6] = [Gate::G1, Gate::G2, Gate::G3, Gate::G4, Gate::G5, Gate::G6];
    pub fn name(self) -> &'static str {
        match self {
            Gate::G1 => "G1",
            Gate::G2 => "G2",
            Gate::G3 => "G3",
            Gate::G4 => "G4",
            Gate::G5 => "G5",
            Gate::G6 => "G6",
        }
    }
    /// i18n key of the gate's one-line meaning.
    pub fn key(self) -> &'static str {
        match self {
            Gate::G1 => "gate.g1",
            Gate::G2 => "gate.g2",
            Gate::G3 => "gate.g3",
            Gate::G4 => "gate.g4",
            Gate::G5 => "gate.g5",
            Gate::G6 => "gate.g6",
        }
    }
}

/// How much is known about an option's gain.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Evidence {
    /// Measured on this project's own A/B runs.
    Measured,
    /// One measurement by the source's author, not repeated here.
    Author,
    /// A number with no data behind it.
    Claimed,
    /// Nothing measured.
    None,
}

impl Evidence {
    pub fn key(self) -> &'static str {
        match self {
            Evidence::Measured => "evidence.measured",
            Evidence::Author => "evidence.author",
            Evidence::Claimed => "evidence.claimed",
            Evidence::None => "evidence.none",
        }
    }
}

/// One opt-in option.
#[derive(Debug)]
pub struct OptionDef {
    pub id: &'static str,
    pub tier: Tier,
    /// The gate it gives up (none of today's options does).
    pub gate: Option<Gate>,
    /// Variables set while the option is on.
    pub vars: &'static [(&'static str, &'static str)],
    /// Part of the program's shader-cache identity: turning it on or off
    /// means the shaders are prepared again.
    pub keyed: bool,
    /// Only offered on cards of this vendor.
    pub vendor: Option<GpuVendor>,
    /// Only offered on this card family.
    pub family: Option<GpuFamily>,
    pub evidence: Evidence,
    /// Where the option comes from: a project name kept for CREDITS.md,
    /// never shown in the window.
    pub source: &'static str,
    /// Shown only when "Show advanced" is on (or when it is on, or searched).
    pub advanced: bool,
    /// A choice of values instead of on and off: `(id, value)` pairs. The
    /// option then has exactly one variable; it gets the chosen value (the
    /// first pair's when nothing is chosen). Labels: `opt.<id>.<choice id>`.
    pub choices: &'static [(&'static str, &'static str)],
}

const fn opt(
    id: &'static str,
    tier: Tier,
    vars: &'static [(&'static str, &'static str)],
    keyed: bool,
    evidence: Evidence,
    source: &'static str,
) -> OptionDef {
    OptionDef {
        id,
        tier,
        gate: None,
        vars,
        keyed,
        vendor: None,
        family: None,
        evidence,
        source,
        advanced: false,
        choices: &[],
    }
}

const fn advanced(mut o: OptionDef) -> OptionDef {
    o.advanced = true;
    o
}

const fn choices(mut o: OptionDef, c: &'static [(&'static str, &'static str)]) -> OptionDef {
    o.choices = c;
    o
}

/// Every opt-in option, in display order within its tier.
pub const OPTIONS: &[OptionDef] = &[
    // ---- Safe tuning ----
    opt(
        "thread_layout",
        Tier::SafeTuning,
        &[("LARP_CORE_THREADS", "main")],
        true,
        Evidence::Measured,
        "csr daily",
    ),
    opt(
        "cores_fast",
        Tier::SafeTuning,
        &[("LARP_CORES", "fast")],
        false,
        Evidence::None,
        "csr (larp)",
    ),
    opt(
        "read_ahead",
        Tier::SafeTuning,
        &[("LARP_STREAM_READ_AHEAD", "1")],
        false,
        Evidence::None,
        "csr (larp)",
    ),
    // Unset, the program records on the most threads its build allows; 5 is
    // the title's own count (its F1 row `recording_threads = title`).
    choices(
        opt(
            "recording_threads",
            Tier::SafeTuning,
            &[("HUSTLER_SUBRENDER_WORKERS", "5")],
            false,
            Evidence::None,
            "csr",
        ),
        &[("5", "5")],
    ),
    choices(
        opt(
            "xell_tick",
            Tier::SafeTuning,
            &[("LARP_XELL_TICK", "1")],
            false,
            Evidence::None,
            "Clancy v2.0.1",
        ),
        &[("tick", "1")],
    ),
    advanced(choices(
        opt(
            "xefg_resume",
            Tier::SafeTuning,
            &[("LARP_XEFG_RESUME_FRAMES", "2")],
            false,
            Evidence::None,
            "Clancy v2.0.1",
        ),
        &[("2", "2"), ("3", "3"), ("4", "4"), ("6", "6"), ("10", "10")],
    )),
    // ---- Changes the picture ----
    // The 16x itself is the program's menu row `aniso` (a variable would fix
    // it): `engine::native::OPTION_ROWS`.
    opt(
        "anisotropy16",
        Tier::ChangesPicture,
        &[("HUSTLER_ANISO_ALL", "1")],
        false,
        Evidence::None,
        "victory-bogdy, jaxe",
    ),
    // sov87's dynamic weather progression and seasonal schedule fix
    // (`engine/weather.rs`), no settings row; a patch of the title's code,
    // nothing translated.
    opt(
        "weather_fix",
        Tier::ChangesPicture,
        &[("HUSTLER_WEATHER_FIX", "1")],
        false,
        Evidence::None,
        "csr, larpcity #5574, sov87",
    ),
    opt(
        "upscaler_masks",
        Tier::ChangesPicture,
        &[("LARP_UPSCALER_MASKS", "1")],
        false,
        Evidence::None,
        "mothercore, PengVIn",
    ),
    // ---- Experimental shortcuts ----
    opt(
        "mmcss",
        Tier::Experimental,
        &[("LARP_MMCSS_GAMES", "1")],
        false,
        Evidence::None,
        "Dagorhir",
    ),
    opt(
        "job_ring",
        Tier::Experimental,
        &[("LARP_JOB_RING", "1")],
        false,
        Evidence::None,
        "Clancy v2.0.1",
    ),
];

pub fn find(id: &str) -> Option<&'static OptionDef> {
    OPTIONS.iter().find(|o| o.id == id)
}

impl OptionDef {
    /// Offered on this PC (vendor/family restricted options elsewhere are
    /// shown greyed with the reason).
    pub fn available(&self, hw: &Hardware) -> bool {
        self.vendor.is_none_or(|v| v == hw.gpu_vendor)
            && self.family.is_none_or(|f| f == hw.gpu_family)
    }

    /// The value of the option's variable for choice `choice` (an id of
    /// [`Self::choices`]); `None` for an unknown choice.
    pub fn choice_value(&self, choice: &str) -> Option<&'static str> {
        self.choices
            .iter()
            .find(|(id, _)| *id == choice)
            .map(|(_, v)| *v)
    }

    /// The option's id for a choice, as `'static` (`None` if unknown).
    pub fn choice_id(&self, choice: &str) -> Option<&'static str> {
        self.choices
            .iter()
            .find(|(id, _)| *id == choice)
            .map(|(id, _)| *id)
    }

    /// i18n key of a choice's label, `opt.<id>.<choice>`; `default` names
    /// the engine's own value (nothing set).
    pub fn choice_key(&self, choice: &str) -> String {
        format!("opt.{}.{choice}", self.id)
    }

    /// i18n keys: `opt.<id>` (title) and `opt.<id>.desc`.
    pub fn title_key(&self) -> String {
        format!("opt.{}", self.id)
    }
    pub fn desc_key(&self) -> String {
        format!("opt.{}.desc", self.id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn catalogue_is_consistent() {
        let mut ids = BTreeSet::new();
        for o in OPTIONS {
            assert!(ids.insert(o.id), "duplicate option {}", o.id);
            assert!(!o.vars.is_empty(), "{} sets nothing", o.id);
            for (k, v) in o.vars {
                assert!(
                    (k.starts_with("LARP_") || k.starts_with("HUSTLER_")) && !v.is_empty(),
                    "{}: {k}",
                    o.id
                );
                assert!(!k.ends_with("_OWNED") && *k != "LARP_MODS", "{}: {k}", o.id);
            }
            // Exactly the gate-relaxing options name a gate.
            assert_eq!(o.gate.is_some(), o.tier == Tier::RelaxesGate, "{}", o.id);
            // A choice option sets one variable, to its first choice by
            // default; choice ids are never on/off words or `default`.
            if !o.choices.is_empty() {
                assert_eq!(o.vars.len(), 1, "{}", o.id);
                assert_eq!(o.vars[0].1, o.choices[0].1, "{}", o.id);
                let mut seen = BTreeSet::new();
                for (c, v) in o.choices {
                    assert!(seen.insert(*c) && !v.is_empty(), "{}: {c}", o.id);
                    assert!(
                        crate::config::parse_flag(c).is_none() && *c != "default",
                        "{}: {c}",
                        o.id
                    );
                }
            }
        }
        // No two options share a variable.
        for a in OPTIONS {
            for b in OPTIONS.iter().filter(|b| b.id != a.id) {
                assert!(
                    !a.vars
                        .iter()
                        .any(|(k, _)| b.vars.iter().any(|(j, _)| j == k)),
                    "{} / {}",
                    a.id,
                    b.id
                );
            }
        }
    }

    #[test]
    fn the_programs_own_switches() {
        // The 16x is a menu row, never the variable that would fix it.
        assert_eq!(
            find("anisotropy16").unwrap().vars,
            [("HUSTLER_ANISO_ALL", "1")]
        );
        // The weather fix is not part of the shaders.
        let w = find("weather_fix").unwrap();
        assert_eq!(w.vars, [("HUSTLER_WEATHER_FIX", "1")]);
        assert!(!w.keyed);
        let workers = find("recording_threads").unwrap();
        assert_eq!(workers.vars, [("HUSTLER_SUBRENDER_WORKERS", "5")]);
        assert_eq!(workers.choice_value("5"), Some("5"));
        assert_eq!(workers.choice_value("6"), None);
        assert_eq!(find("job_ring").unwrap().tier, Tier::Experimental);
        assert!(find("daily_exact").is_none() && find("pipeline_budget").is_none());
    }
}
