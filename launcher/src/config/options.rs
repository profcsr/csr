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
    /// Reports, logs, the knobs of other options, and the engine's own
    /// guards and exactness fixes turned off to compare: for a bug report
    /// or an A/B, never needed to play.
    Diagnostics,
}

impl Tier {
    pub const ALL: [Tier; 5] = [
        Tier::SafeTuning,
        Tier::ChangesPicture,
        Tier::RelaxesGate,
        Tier::Experimental,
        Tier::Diagnostics,
    ];

    /// Left out of a safe start (and of the safe-mode offer).
    pub fn is_risky(self) -> bool {
        matches!(
            self,
            Tier::RelaxesGate | Tier::Experimental | Tier::Diagnostics
        )
    }

    /// i18n key stem: `tier.<x>` (name), `tier.<x>.desc`, `tier.<x>.badge`.
    pub fn key(self) -> &'static str {
        match self {
            Tier::SafeTuning => "tier.safe",
            Tier::ChangesPicture => "tier.picture",
            Tier::RelaxesGate => "tier.gate",
            Tier::Experimental => "tier.experimental",
            Tier::Diagnostics => "tier.diagnostics",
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
    /// While on, the picture is not the declared console preset's (G6):
    /// every "Changes the picture" option, and an exactness fix or picture
    /// fix of the engine's turned off.
    pub picture: bool,
    /// Variables set while the option is on (none for an option that is
    /// only a row of the program's files, `engine::native::OPTION_ROWS`).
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
        picture: matches!(tier, Tier::ChangesPicture),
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

/// An option of the Diagnostics tier that changes the picture while on
/// (an exactness or picture fix of the engine's turned off).
const fn picture(mut o: OptionDef) -> OptionDef {
    o.picture = true;
    o
}

/// Only offered on this vendor's cards.
const fn only(mut o: OptionDef, v: GpuVendor) -> OptionDef {
    o.vendor = Some(v);
    o
}

/// Only offered on this card family.
const fn only_family(mut o: OptionDef, f: GpuFamily) -> OptionDef {
    o.family = Some(f);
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
    choices(
        only(
            opt(
                "gpu_awake_light",
                Tier::SafeTuning,
                &[],
                false,
                Evidence::None,
                "larp",
            ),
            GpuVendor::Amd,
        ),
        &[("light", "1"), ("count", "count")],
    ),
    choices(
        opt(
            "monitor",
            Tier::SafeTuning,
            &[],
            false,
            Evidence::None,
            "larp-more-better v0.8.1",
        ),
        &[("2", "2"), ("3", "3"), ("4", "4")],
    ),
    advanced(choices(
        opt(
            "menu_keys",
            Tier::SafeTuning,
            &[],
            false,
            Evidence::None,
            "vodka v0.9.1 (#4440)",
        ),
        &[
            ("f10_f1", "F10,F1"),
            ("f11_f10", "F11,F10"),
            ("f1_f11", "F1,F11"),
        ],
    )),
    advanced(choices(
        opt(
            "overlay_key",
            Tier::SafeTuning,
            &[],
            false,
            Evidence::None,
            "vodka v0.9.0 (#4204)",
        ),
        &[("f2", "F2"), ("f3", "F3"), ("f11", "F11")],
    )),
    advanced(choices(
        only(
            opt(
                "dlss_keep_sr",
                Tier::SafeTuning,
                &[],
                false,
                Evidence::None,
                "vodka v0.9.2",
            ),
            GpuVendor::Nvidia,
        ),
        &[("always", "1"), ("never", "0")],
    )),
    choices(
        opt(
            "kept_textures",
            Tier::SafeTuning,
            &[],
            false,
            Evidence::None,
            "Hustler AMD beta 3 (Macko)",
        ),
        &[("auto", "auto"), ("1024", "1024"), ("2048", "2048")],
    ),
    opt(
        "audio_mmcss",
        Tier::SafeTuning,
        &[],
        false,
        Evidence::None,
        "vodka v0.9.2 (#5286)",
    ),
    opt(
        "dstorage_shield",
        Tier::SafeTuning,
        &[],
        false,
        Evidence::None,
        "larp (vodka v0.9.1)",
    ),
    advanced(choices(
        opt(
            "dstorage_memprio",
            Tier::SafeTuning,
            &[],
            false,
            Evidence::None,
            "larp",
        ),
        &[("low", "low"), ("verylow", "verylow")],
    )),
    advanced(opt(
        "ime_keep",
        Tier::SafeTuning,
        &[],
        false,
        Evidence::None,
        "larp",
    )),
    advanced(opt(
        "open_as_set",
        Tier::SafeTuning,
        &[],
        false,
        Evidence::None,
        "vodka v0.9.2",
    )),
    advanced(opt(
        "no_rebar",
        Tier::SafeTuning,
        &[],
        false,
        Evidence::None,
        "Nerr 7.0",
    )),
    opt(
        "flight_mouse",
        Tier::SafeTuning,
        &[],
        false,
        Evidence::None,
        "larp",
    ),
    opt(
        "map_wheel_invert",
        Tier::SafeTuning,
        &[],
        false,
        Evidence::None,
        "larp",
    ),
    opt(
        "wheel_radial_panels",
        Tier::SafeTuning,
        &[],
        false,
        Evidence::None,
        "larp (#5304)",
    ),
    choices(
        opt(
            "gas_ramp",
            Tier::SafeTuning,
            &[],
            false,
            Evidence::None,
            "vodka v0.9.2 (#45, #50)",
        ),
        &[
            ("150", "150"),
            ("300", "300"),
            ("500", "500"),
            ("800", "800"),
            ("1200", "1200"),
        ],
    ),
    choices(
        opt(
            "smooth_steering",
            Tier::SafeTuning,
            &[],
            false,
            Evidence::None,
            "larp",
        ),
        &[("60", "60"), ("120", "120"), ("200", "200"), ("300", "300")],
    ),
    choices(
        opt(
            "ads_sensitivity",
            Tier::SafeTuning,
            &[],
            false,
            Evidence::None,
            "larp",
        ),
        &[
            ("0.5", "0.5"),
            ("0.6", "0.6"),
            ("0.7", "0.7"),
            ("0.8", "0.8"),
            ("0.9", "0.9"),
            ("1.1", "1.1"),
            ("1.25", "1.25"),
            ("1.5", "1.5"),
            ("2", "2"),
        ],
    ),
    choices(
        opt(
            "stick_drag_range",
            Tier::SafeTuning,
            &[],
            false,
            Evidence::None,
            "larp",
        ),
        &[
            ("200", "200"),
            ("400", "400"),
            ("800", "800"),
            ("1600", "1600"),
            ("3200", "3200"),
        ],
    ),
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
    // (`engine/weather.rs`): the F10 row `weather_fix` (written there, never
    // `HUSTLER_WEATHER_FIX`, which would hold the row); a patch of the
    // title's code, nothing translated.
    opt(
        "weather_fix",
        Tier::ChangesPicture,
        &[],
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
    // Translator rules that rewrite title programs by hash (csr-pack keys on
    // them, so turning one on or off makes the pack again, then the shaders).
    opt(
        "shadow_classify_fix",
        Tier::ChangesPicture,
        &[("LARP_SHADOW_CLASSIFY_FIX", "1")],
        true,
        Evidence::None,
        "Vertex v3.2.4, tequila, larp-more-better v0.6.3",
    ),
    opt(
        "rt_shadow_denoise_fix",
        Tier::ChangesPicture,
        &[("LARP_RT_SHADOW_DENOISE_FIX", "1")],
        true,
        Evidence::None,
        "PengVIn",
    ),
    opt(
        "gi_disocclusion_fix",
        Tier::ChangesPicture,
        &[("LARP_GI_DISOCCLUSION_FIX", "1")],
        true,
        Evidence::None,
        "vodka #3801",
    ),
    opt(
        "haze_tight_history",
        Tier::ChangesPicture,
        &[("LARP_HAZE_TIGHT_HISTORY", "1")],
        true,
        Evidence::None,
        "vodka #4018",
    ),
    opt(
        "shadow_atlas_layout",
        Tier::ChangesPicture,
        &[("LARP_SHADOW_ATLAS_LAYOUT", "1")],
        true,
        Evidence::None,
        "larp-more-better v0.8.1, tequila, vodka",
    ),
    // The player's own ReShade64.dll beside the program; csr never ships or downloads it.
    opt(
        "reshade",
        Tier::ChangesPicture,
        &[],
        false,
        Evidence::None,
        "Nerr larp-nerr 7.0 (ReShade by crosire, BSD-3-Clause, not shipped)",
    ),
    only_family(
        opt(
            "fsr_ray_regen",
            Tier::ChangesPicture,
            &[],
            false,
            Evidence::None,
            "larp (picks110), AMD FidelityFX SDK v2.4.0",
        ),
        GpuFamily::Rdna4,
    ),
    opt(
        "full_reflections",
        Tier::ChangesPicture,
        &[],
        false,
        Evidence::None,
        "vodka, larp",
    ),
    opt(
        "optiscaler",
        Tier::ChangesPicture,
        &[],
        false,
        Evidence::None,
        "larp (picks155x)",
    ),
    opt(
        "hair_shadow_fix",
        Tier::ChangesPicture,
        &[],
        false,
        Evidence::None,
        "larp-more-better",
    ),
    opt(
        "mip_bias_floor",
        Tier::ChangesPicture,
        &[],
        false,
        Evidence::None,
        "larp",
    ),
    opt(
        "rt_experimental",
        Tier::ChangesPicture,
        &[],
        false,
        Evidence::None,
        "larp-more-better v0.6.3",
    ),
    choices(
        opt(
            "rt_ultra",
            Tier::ChangesPicture,
            &[],
            false,
            Evidence::None,
            "larp-more-better v0.6.3",
        ),
        &[("crisp", "crisp"), ("max", "max"), ("raw", "raw")],
    ),
    opt(
        "rain_linear",
        Tier::ChangesPicture,
        &[],
        false,
        Evidence::None,
        "larp (#5574)",
    ),
    choices(
        opt(
            "rain_sky",
            Tier::ChangesPicture,
            &[],
            false,
            Evidence::None,
            "larp (#5574)",
        ),
        &[("base", "1"), ("mission", "36")],
    ),
    choices(
        opt(
            "stream_speed_rule",
            Tier::ChangesPicture,
            &[],
            false,
            Evidence::None,
            "vodka v0.9.1 (8eb5f97)",
        ),
        &[("unlimited", "off"), ("soft", "soft")],
    ),
    advanced(opt(
        "allow_taa_off",
        Tier::ChangesPicture,
        &[],
        false,
        Evidence::None,
        "vodka v0.9.0",
    )),
    advanced(opt(
        "sampler_point_mip",
        Tier::ChangesPicture,
        &[],
        false,
        Evidence::None,
        "larp (upstream #6531)",
    )),
    only(
        opt(
            "dlss_mask_combine",
            Tier::ChangesPicture,
            &[],
            false,
            Evidence::None,
            "vodka v0.9.2 (#4265)",
        ),
        GpuVendor::Nvidia,
    ),
    only(
        opt(
            "rr_raw",
            Tier::ChangesPicture,
            &[],
            false,
            Evidence::None,
            "Beer RR via vodka v0.9.2",
        ),
        GpuVendor::Nvidia,
    ),
    only(
        opt(
            "rr_sanitize",
            Tier::ChangesPicture,
            &[],
            false,
            Evidence::None,
            "larp-more-better v0.8.1",
        ),
        GpuVendor::Nvidia,
    ),
    only(
        opt(
            "rr_specular_motion",
            Tier::ChangesPicture,
            &[],
            false,
            Evidence::None,
            "vodka v0.9.2",
        ),
        GpuVendor::Nvidia,
    ),
    only(
        opt(
            "rr_water",
            Tier::ChangesPicture,
            &[],
            false,
            Evidence::None,
            "vodka v0.9.2",
        ),
        GpuVendor::Nvidia,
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
    advanced(opt(
        "exact_trig",
        Tier::Experimental,
        &[("LARP_EXACT_TRIG", "1")],
        true,
        Evidence::None,
        "PengVIn turns.rs, larp",
    )),
    opt(
        "fg_reset_guard",
        Tier::Experimental,
        &[],
        false,
        Evidence::None,
        "csr",
    ),
    advanced(choices(
        opt(
            "frame_warp_own",
            Tier::Experimental,
            &[],
            false,
            Evidence::None,
            "csr",
        ),
        &[("always", "1"), ("never", "0")],
    )),
    opt(
        "hdr_refresh",
        Tier::Experimental,
        &[],
        false,
        Evidence::None,
        "vodka v0.9.2 (#1287)",
    ),
    opt(
        "audio_pacer_hires",
        Tier::Experimental,
        &[],
        false,
        Evidence::None,
        "larp-more-better v0.7.0 (#219), tequila",
    ),
    opt(
        "frame_waitable_timer",
        Tier::Experimental,
        &[],
        false,
        Evidence::None,
        "vodka v0.9.0",
    ),
    advanced(choices(
        opt(
            "jobpool_scale",
            Tier::Experimental,
            &[],
            false,
            Evidence::None,
            "larp-more-better v0.8.1",
        ),
        &[("2", "2"), ("3", "3"), ("4", "4")],
    )),
    opt(
        "load_hand_over",
        Tier::Experimental,
        &[],
        false,
        Evidence::None,
        "tequila v0.6.0",
    ),
    choices(
        opt(
            "load_poll",
            Tier::Experimental,
            &[],
            false,
            Evidence::None,
            "tequila v0.6.0",
        ),
        &[("800", "800"), ("500", "500")],
    ),
    opt(
        "title_guards",
        Tier::Experimental,
        &[],
        false,
        Evidence::None,
        "clancy-larp (1d7c05df3)",
    ),
    // ---- Diagnostics ----
    advanced(picture(opt(
        "d16_bias_off",
        Tier::Diagnostics,
        &[],
        true,
        Evidence::None,
        "csr",
    ))),
    advanced(picture(opt(
        "far_fence_off",
        Tier::Diagnostics,
        &[],
        false,
        Evidence::None,
        "csr",
    ))),
    advanced(picture(opt(
        "tree_fix_off",
        Tier::Diagnostics,
        &[],
        false,
        Evidence::None,
        "larp-more-better v0.8.1, tequila v0.6.0",
    ))),
    advanced(picture(opt(
        "reflection_tiles_off",
        Tier::Diagnostics,
        &[],
        false,
        Evidence::None,
        "vodka #5189, larp-more-better v0.8.1",
    ))),
    advanced(choices(
        picture(opt(
            "ultra_probe_atlas",
            Tier::Diagnostics,
            &[],
            false,
            Evidence::None,
            "larp-more-better v0.8.1",
        )),
        &[("title", "32")],
    )),
    advanced(picture(opt(
        "ultra_reflection_upscale_off",
        Tier::Diagnostics,
        &[],
        false,
        Evidence::None,
        "larp-more-better v0.6.2",
    ))),
    advanced(picture(opt(
        "water_full_record_off",
        Tier::Diagnostics,
        &[],
        false,
        Evidence::None,
        "larp-more-better v0.8.1 (after Nerr, vodka #533)",
    ))),
    advanced(only(
        picture(opt(
            "dlss_jitter_area",
            Tier::Diagnostics,
            &[],
            false,
            Evidence::None,
            "funk-larp v2.2.0 via larp",
        )),
        GpuVendor::Nvidia,
    )),
    advanced(choices(
        opt(
            "driver_cache_trim",
            Tier::Diagnostics,
            &[],
            false,
            Evidence::None,
            "clancy via larp",
        ),
        &[("always", "1"), ("never", "0")],
    )),
    advanced(choices(
        opt(
            "bg_mode",
            Tier::Diagnostics,
            &[],
            false,
            Evidence::None,
            "vodka v0.9.2",
        ),
        &[
            ("no_work", "no-work"),
            ("no_profiling", "no-profiling"),
            ("allowed", "allowed"),
            ("d3d_default", "default"),
        ],
    )),
    advanced(choices(
        opt(
            "view_finish_guard",
            Tier::Diagnostics,
            &[],
            false,
            Evidence::None,
            "larp-more-better v0.8.1",
        ),
        &[("guard", "1"), ("report", "report")],
    )),
    advanced(choices(
        only_family(
            opt(
                "fsr_rr_bypass",
                Tier::Diagnostics,
                &[],
                false,
                Evidence::None,
                "csr",
            ),
            GpuFamily::Rdna4,
        ),
        &[("none", "0"), ("2", "2"), ("4", "4")],
    )),
    advanced(choices(
        only_family(
            opt(
                "fsr_rr_diffuse_hit",
                Tier::Diagnostics,
                &[],
                false,
                Evidence::None,
                "csr",
            ),
            GpuFamily::Rdna4,
        ),
        &[("5", "5"), ("20", "20"), ("50", "50")],
    )),
    advanced(choices(
        only_family(
            opt(
                "fsr_rr_max_radiance",
                Tier::Diagnostics,
                &[],
                false,
                Evidence::None,
                "csr",
            ),
            GpuFamily::Rdna4,
        ),
        &[("amd", "0"), ("50", "50"), ("200", "200"), ("1000", "1000")],
    )),
    advanced(choices(
        only_family(
            opt(
                "fsr_rr_split",
                Tier::Diagnostics,
                &[],
                false,
                Evidence::None,
                "csr",
            ),
            GpuFamily::Rdna4,
        ),
        &[("albedo", "albedo"), ("specular", "specular")],
    )),
    advanced(choices(
        only_family(
            opt(
                "fsr_rr_stability",
                Tier::Diagnostics,
                &[],
                false,
                Evidence::None,
                "csr",
            ),
            GpuFamily::Rdna4,
        ),
        &[("0.25", "0.25"), ("0.75", "0.75"), ("amd", "1")],
    )),
    advanced(only_family(
        opt(
            "fsr_rr_validation",
            Tier::Diagnostics,
            &[],
            false,
            Evidence::None,
            "csr",
        ),
        GpuFamily::Rdna4,
    )),
    advanced(choices(
        opt(
            "rain_exponent",
            Tier::Diagnostics,
            &[],
            false,
            Evidence::None,
            "larp (#5574)",
        ),
        &[("0.25", "0.25"), ("0.75", "0.75")],
    )),
    advanced(opt(
        "entry_type_guard_off",
        Tier::Diagnostics,
        &[],
        false,
        Evidence::None,
        "Clancy v2.0.1 (438d71cd)",
    )),
    advanced(opt(
        "frame_batch_guard_off",
        Tier::Diagnostics,
        &[],
        false,
        Evidence::None,
        "larp (larpcity #2989)",
    )),
    advanced(opt(
        "pool_full_guard_off",
        Tier::Diagnostics,
        &[],
        false,
        Evidence::None,
        "larp-more-better v0.8.1",
    )),
    advanced(opt(
        "node_lock_pair_off",
        Tier::Diagnostics,
        &[],
        false,
        Evidence::None,
        "tequila v0.6.0",
    )),
    advanced(opt(
        "scene_queue_room_off",
        Tier::Diagnostics,
        &[],
        false,
        Evidence::None,
        "Clancy v2.0.1 (cb464ac9)",
    )),
    advanced(opt(
        "exit_game_off",
        Tier::Diagnostics,
        &[],
        false,
        Evidence::None,
        "larp-more-better v0.8.1",
    )),
    advanced(opt(
        "mouse_reclaim_off",
        Tier::Diagnostics,
        &[],
        false,
        Evidence::None,
        "funk-larp v2.2.0 via larp",
    )),
    advanced(opt(
        "pad_taps_off",
        Tier::Diagnostics,
        &[],
        false,
        Evidence::None,
        "larp",
    )),
    advanced(opt(
        "jobpool_log_off",
        Tier::Diagnostics,
        &[],
        false,
        Evidence::None,
        "larp-more-better v0.8.1",
    )),
    advanced(choices(
        opt(
            "log_keep",
            Tier::Diagnostics,
            &[("LARP_LOG_KEEP", "0")],
            false,
            Evidence::None,
            "Hustler AMD beta 3",
        ),
        &[("none", "0"), ("10", "10"), ("100", "100")],
    )),
    advanced(choices(
        opt(
            "node_wait",
            Tier::Diagnostics,
            &[],
            false,
            Evidence::None,
            "tequila v0.6.0",
        ),
        &[("never", "0"), ("30", "30"), ("60", "60")],
    )),
    advanced(choices(
        opt(
            "stall_watch",
            Tier::Diagnostics,
            &[],
            false,
            Evidence::None,
            "larp",
        ),
        &[("never", "0"), ("60", "60")],
    )),
    advanced(opt(
        "stall_removed_check_off",
        Tier::Diagnostics,
        &[],
        false,
        Evidence::None,
        "larp (after vodka #3966)",
    )),
    advanced(opt(
        "title_watchdog_off",
        Tier::Diagnostics,
        &[],
        false,
        Evidence::None,
        "larp (VIctory-NVIDIA #1428)",
    )),
    advanced(choices(
        opt(
            "kept_seconds",
            Tier::Diagnostics,
            &[],
            false,
            Evidence::None,
            "Hustler AMD beta 3 (Macko)",
        ),
        &[("60", "60"), ("600", "600")],
    )),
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
            // An option sets variables, or is a row of the program's files.
            assert!(
                !o.vars.is_empty() || crate::engine::native::row_of_option(o.id).is_some(),
                "{} sets nothing",
                o.id
            );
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
            if !o.choices.is_empty() && !o.vars.is_empty() {
                assert_eq!(o.vars.len(), 1, "{}", o.id);
                assert_eq!(o.vars[0].1, o.choices[0].1, "{}", o.id);
            }
            if !o.choices.is_empty() {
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

    /// Each engine switch of the 2026-12-25 ports: an option sets it (only
    /// when it differs from the engine's default), or a row of the
    /// program's files stands for it (`engine::native::OPTION_ROWS`, the
    /// Graphics page's rows), or it is set by the launcher itself.
    #[test]
    fn todays_switches_are_reachable_with_the_engines_defaults() {
        use crate::engine::native::{F1_START_ROWS, OPTION_ROWS, OptionRow};
        // The F1 start row an option writes for the switch, if it has one.
        let row_for = |k: &str| -> Option<&'static OptionRow> {
            let (key, ..) = F1_START_ROWS.iter().find(|(_, s, _)| *s == k)?;
            OPTION_ROWS.iter().find(|r| r.key == *key)
        };
        let set = |k: &str| {
            OPTIONS
                .iter()
                .find(|o| o.vars.iter().any(|(v, _)| *v == k))
                .or_else(|| row_for(k).and_then(|r| find(r.option)))
                .unwrap_or_else(|| panic!("{k}: no option"))
        };
        for k in [
            "LARP_ALLOW_TAA_OFF",
            "LARP_D3D12_BG_MODE",
            "LARP_DLSS_KEEP_SR",
            "LARP_DLSS_MASK_COMBINE",
            "LARP_DRIVER_CACHE_TRIM",
            "LARP_FG_RESET_GUARD",
            "LARP_FRAME_WARP_OWN",
            "LARP_FSR_RAY_REGEN_BYPASS",
            "LARP_FSR_RAY_REGEN_DIFFUSE_HIT",
            "LARP_FSR_RAY_REGEN_MAX_RADIANCE",
            "LARP_FSR_RAY_REGEN_SPLIT",
            "LARP_FSR_RAY_REGEN_STABILITY",
            "LARP_FSR_RAY_REGEN_VALIDATION",
            "LARP_GPU_AWAKE_LIGHT",
            "LARP_HAIR_SHADOW_FIX",
            "LARP_HDR_REFRESH",
            "LARP_MIP_BIAS_FLOOR",
            "LARP_MONITOR",
            "LARP_RR_RAW",
            "LARP_RR_SANITIZE_COLOR",
            "LARP_RR_SPECULAR_MOTION",
            "LARP_RR_WATER",
            "LARP_RT_EXPERIMENTAL",
            "LARP_RT_ULTRA",
            "LARP_SAMPLER_POINT_MIP_ANISO",
            "LARP_VIEW_FINISH_GUARD",
            "LARP_WEATHER_RAIN_LINEAR",
            "LARP_WEATHER_RAIN_LINEAR_EXP",
            "LARP_WEATHER_RAIN_SKY",
            "LARP_AUDIO_MMCSS",
            "LARP_AUDIO_PACER_HIRES",
            "LARP_DSTORAGE_MEMPRIO",
            "LARP_DSTORAGE_SHIELD",
            "LARP_FRAME_WAITABLE_TIMER",
            "LARP_JOBPOOL_SCALE",
            "LARP_LOAD_HAND_OVER",
            "LARP_LOAD_POLL_US",
            "LARP_LOG_KEEP",
            "LARP_MENU_KEYS",
            "LARP_NODE_WAIT_S",
            "LARP_OVERLAY_KEY",
            "LARP_PC_RENDER_KEPT_MIB",
            "LARP_PC_RENDER_KEPT_SECONDS",
            "LARP_STALL_S",
            "LARP_STREAM_SPEED_RULE",
            "LARP_TITLE_GUARDS",
            "LARP_RESHADE",
        ] {
            set(k);
        }
        // Switches on by default: an option only ever turns them off.
        for k in [
            "LARP_D16_BIAS",
            "LARP_DLSS_JITTER_FLOOR",
            "LARP_REFLECTION_TILES",
            "LARP_TREE_FIX",
            "LARP_ULTRA_REFLECTION_UPSCALE",
            "LARP_WATER_FULL_RECORD",
            "LARP_WINDOW_FENCE",
            "LARP_ENTRY_TYPE_GUARD",
            "LARP_EXIT_GAME",
            "LARP_FRAME_BATCH_GUARD",
            "LARP_IME_DETACH",
            "LARP_JOBPOOL_LOG",
            "LARP_MOUSE_RECLAIM",
            "LARP_NODE_LOCK_PAIR",
            "LARP_PAD_TAPS",
            "LARP_POOL_FULL_GUARD",
            "LARP_SCENE_QUEUE_ROOM",
            "LARP_STALL_REMOVED_CHECK",
            "LARP_TITLE_WATCHDOG",
            "LARP_WINDOW_PLACE",
        ] {
            let o = set(k);
            match row_for(k) {
                Some(r) => assert!(o.vars.is_empty() && (r.on, r.off) == ("0", ""), "{k}"),
                None => assert_eq!(o.vars, [(k, "0")], "{k}"),
            }
            assert!(o.choices.is_empty() && o.advanced, "{k}");
        }
        // A value that is the engine's own default is never one of a choice option's.
        for (k, own) in [
            ("LARP_ULTRA_PROBE_ATLAS", "16"),
            ("LARP_LOG_KEEP", "30"),
            ("LARP_NODE_WAIT_S", "15"),
            ("LARP_STALL_S", "20"),
            ("LARP_PC_RENDER_KEPT_SECONDS", "180"),
            ("LARP_FSR_RAY_REGEN_BYPASS", "1"),
            ("LARP_FSR_RAY_REGEN_DIFFUSE_HIT", "10"),
            ("LARP_FSR_RAY_REGEN_STABILITY", "0.5"),
            ("LARP_FSR_RAY_REGEN_SPLIT", "roughness"),
            ("LARP_WEATHER_RAIN_LINEAR_EXP", "0.5"),
            ("LARP_MONITOR", "1"),
            ("LARP_MENU_KEYS", "F1,F10"),
            ("LARP_OVERLAY_KEY", "F9"),
        ] {
            let o = set(k);
            assert!(o.choices.iter().all(|(_, v)| *v != own), "{k}");
        }
        // Rows of the program's files stand for these (written there, so
        // F1 and F10 keep changing them).
        for id in [
            "weather_fix",
            "fsr_ray_regen",
            "full_reflections",
            "optiscaler",
            "no_rebar",
            "flight_mouse",
            "map_wheel_invert",
            "wheel_radial_panels",
            "gas_ramp",
            "smooth_steering",
            "ads_sensitivity",
            "stick_drag_range",
        ] {
            assert!(find(id).unwrap().vars.is_empty(), "{id}");
            assert!(crate::engine::native::row_of_option(id).is_some(), "{id}");
        }
        // So do the F1 start rows of the engine's switches: the option is
        // the row, never the variable.
        let mut rows = 0;
        for &(_, k, _) in F1_START_ROWS {
            if let Some(r) = row_for(k) {
                assert!(find(r.option).unwrap().vars.is_empty(), "{k}");
                rows += 1;
            }
        }
        assert_eq!(rows, 67);
        for key in [
            "colour_strength",
            "yellow_cast",
            "tc_chromatic_aberration",
            "tc_crystal_water",
            "tc_gi_probe_bounce",
            "tc_rt_bvh_distance",
            "tc_rt_reflection_roughness",
            "tc_smooth_slod_fade",
            "alert_runtime",
        ] {
            assert!(crate::config::graphics::find(key).is_some(), "{key}");
        }
        assert!(
            crate::config::graphics::find("frame_generator")
                .unwrap()
                .values
                .contains(&"ditto")
        );
        assert!(crate::config::profile::field("LARP_DITTOSR_PATH").is_some());
        // Card gating: NVIDIA-only, AMD-only and RX 9000-only items.
        for id in [
            "dlss_keep_sr",
            "dlss_mask_combine",
            "rr_raw",
            "rr_sanitize",
            "rr_specular_motion",
            "rr_water",
            "dlss_jitter_area",
        ] {
            assert_eq!(find(id).unwrap().vendor, Some(GpuVendor::Nvidia), "{id}");
        }
        assert_eq!(
            find("gpu_awake_light").unwrap().vendor,
            Some(GpuVendor::Amd)
        );
        for o in OPTIONS.iter().filter(|o| o.id.starts_with("fsr_r")) {
            assert_eq!(o.family, Some(GpuFamily::Rdna4), "{}", o.id);
        }
        let rx9000 = Hardware {
            gpu_vendor: GpuVendor::Amd,
            gpu_family: GpuFamily::Rdna4,
            ..Default::default()
        };
        let rx6000 = Hardware {
            gpu_family: GpuFamily::Rdna2,
            ..rx9000.clone()
        };
        let fsr = find("fsr_ray_regen").unwrap();
        assert!(fsr.available(&rx9000) && !fsr.available(&rx6000));
        assert!(!find("rr_raw").unwrap().available(&rx9000));
        // None of them gives up a gate; every diagnostic is behind "Show advanced".
        for o in OPTIONS {
            assert!(o.gate.is_none(), "{}", o.id);
            assert!(o.tier != Tier::Diagnostics || o.advanced, "{}", o.id);
            assert!(o.tier != Tier::ChangesPicture || o.picture, "{}", o.id);
        }
        // The depth bias decides pipelines: turning it off prepares shaders again.
        assert!(find("d16_bias_off").unwrap().keyed);
    }

    #[test]
    fn the_programs_own_switches() {
        // The 16x is a menu row, never the variable that would fix it.
        assert_eq!(
            find("anisotropy16").unwrap().vars,
            [("HUSTLER_ANISO_ALL", "1")]
        );
        // The weather fix is the F10 row, not part of the shaders.
        let w = find("weather_fix").unwrap();
        assert!(w.vars.is_empty() && !w.keyed);
        let workers = find("recording_threads").unwrap();
        assert_eq!(workers.vars, [("HUSTLER_SUBRENDER_WORKERS", "5")]);
        assert_eq!(workers.choice_value("5"), Some("5"));
        assert_eq!(workers.choice_value("6"), None);
        assert_eq!(find("job_ring").unwrap().tier, Tier::Experimental);
        assert!(find("daily_exact").is_none() && find("pipeline_budget").is_none());
    }
}
