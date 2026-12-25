//! The program's settings the launcher shows, as they live in its own
//! `settings.ini` (the in-game menu writes the same file, so both always
//! agree). Values are the file's own words; `default` leaves the program's
//! own value, the console's.

use crate::engine::ini::IniDoc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    Display,
    Upscaling,
    FrameGeneration,
    Latency,
    Picture,
    World,
    RayTracing,
    /// The title's own quality keys, untested in this engine: folded away.
    GameQuality,
    /// The native program's own rows around the title (window, power,
    /// sound, alerts): shown on the Options page.
    Program,
    /// The native program's pad stick rows: shown on the Options page.
    Controller,
}

impl Group {
    pub const ALL: [Group; 10] = [
        Group::Display,
        Group::Upscaling,
        Group::FrameGeneration,
        Group::Latency,
        Group::Picture,
        Group::World,
        Group::RayTracing,
        Group::GameQuality,
        Group::Program,
        Group::Controller,
    ];

    /// Shown on the Graphics page (else on the Options page).
    pub fn on_graphics_page(self) -> bool {
        !matches!(self, Group::Program | Group::Controller)
    }
    pub fn key(self) -> &'static str {
        match self {
            Group::Display => "gfxg.display",
            Group::Upscaling => "gfxg.upscaling",
            Group::FrameGeneration => "gfxg.fg",
            Group::Latency => "gfxg.latency",
            Group::Picture => "gfxg.picture",
            Group::World => "gfxg.world",
            Group::RayTracing => "gfxg.rt",
            Group::GameQuality => "gfxg.quality",
            Group::Program => "gfxg.program",
            Group::Controller => "gfxg.controller",
        }
    }
}

/// One setting of the file.
#[derive(Debug)]
pub struct Setting {
    pub key: &'static str,
    /// The file's section: `picture` or `untested`.
    pub section: &'static str,
    pub group: Group,
    /// Every value offered, `default` first.
    pub values: &'static [&'static str],
    /// The fair value: what a fresh config holds (`default` = the title's).
    pub fair: &'static str,
    /// A value other than `fair` changes the picture from the console's.
    pub picture: bool,
}

const ONOFF: &[&str] = &["default", "off", "on"];
/// A time-of-day dial's levels above the console's.
const TC_LEVEL: &[&str] = &["default", "high", "ultra"];
const QUALITY: &[&str] = &["default", "low", "medium", "high", "ultra"];
const DENSITY: &[&str] = &[
    "default", "0%", "10%", "25%", "40%", "50%", "65%", "75%", "85%", "100%", "125%", "150%",
];

const fn s(
    key: &'static str,
    group: Group,
    values: &'static [&'static str],
    fair: &'static str,
    picture: bool,
) -> Setting {
    Setting {
        key,
        section: "picture",
        group,
        values,
        fair,
        picture,
    }
}

const fn rt(key: &'static str, values: &'static [&'static str]) -> Setting {
    Setting {
        key,
        section: "untested",
        group: Group::RayTracing,
        values,
        fair: "default",
        picture: true,
    }
}

/// A title quality key (the engine's `untested` rows, same choices).
const fn q(key: &'static str, values: &'static [&'static str]) -> Setting {
    Setting {
        key,
        section: "untested",
        group: Group::GameQuality,
        values,
        fair: "default",
        picture: true,
    }
}

/// The first-person field of view the native row offers (whole degrees).
const FOV: &[&str] = &[
    "default", "70", "71", "72", "73", "74", "75", "76", "77", "78", "79", "80", "81", "82", "83",
    "84", "85", "86", "87", "88", "89", "90", "91", "92", "93", "94", "95", "96", "97", "98", "99",
    "100", "101", "102", "103", "104", "105", "106", "107", "108", "109", "110", "111", "112",
    "113", "114", "115", "116", "117", "118", "119", "120",
];
/// The title's gamma steps (15 is its default).
const GAMMA: &[&str] = &[
    "default", "0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14",
    "15", "16", "17", "18", "19", "20", "21", "22", "23", "24", "25", "26", "27", "28", "29", "30",
];
const STICK_SCALES: &[&str] = &[
    "default", "25%", "50%", "60%", "70%", "80%", "90%", "100%", "110%", "125%", "150%",
];
const STICK_CURVES: &[&str] = &["default", "linear", "quadratic"];

/// A native row that is no picture change (fair = the program's own).
const fn own(key: &'static str, group: Group, values: &'static [&'static str]) -> Setting {
    s(key, group, values, "default", false)
}

/// A native row that changes the picture from the console's when set.
const fn pic(key: &'static str, group: Group, values: &'static [&'static str]) -> Setting {
    s(key, group, values, "default", true)
}

/// The title's own ray-tracing and quality keys (the file's `untested`
/// section, untested in this program).
pub const SETTINGS: &[Setting] = &[
    rt("rt_directional_shadows", QUALITY),
    rt("rt_local_shadows", QUALITY),
    rt("rt_lod_light_shadows", ONOFF),
    rt("rt_dynamic_shadows", ONOFF),
    q("directional_shadow_quality", QUALITY),
    q("global_illumination_quality", QUALITY),
    q("lighting_quality", QUALITY),
    q("local_shadow_quality", QUALITY),
    q("mirror_quality", QUALITY),
    q("particle_quality", QUALITY),
    q("reflection_quality", QUALITY),
    q("subsurface_scatter_quality", QUALITY),
    q("tessellation", QUALITY),
    q("texture_quality", QUALITY),
    q("volumetrics_quality", QUALITY),
    q("water_quality", QUALITY),
    q("async_compute_enabled", ONOFF),
    q("alpha_transmission", QUALITY),
    q("bvh_quality", QUALITY),
    q("damage_models_enabled", ONOFF),
    q("decal_quality", QUALITY),
    q("decoration_texture_shift", &["default", "0", "1", "2", "3"]),
    q("deepsurface_quality", QUALITY),
    q(
        "directional_screen_space_shadow_quality",
        &["default", "0", "1", "2", "3"],
    ),
    q("fur_display_quality", QUALITY),
    q(
        "grass_lod",
        &["default", "0.25", "0.5", "0.75", "1", "1.5", "2", "4"],
    ),
    q("hair_gpu_memory_budget", QUALITY),
    q("hair_simulation_quality", QUALITY),
    q(
        "object_detail_distance",
        &["default", "0.25", "0.5", "0.75", "1", "1.5", "2", "4"],
    ),
    q(
        "texture_distance_all",
        &["default", "0.25", "0.5", "0.75", "1", "1.5", "2", "4"],
    ),
    q(
        "texture_distance_high_mat",
        &[
            "default", "0.0625", "0.125", "0.1875", "0.25", "0.375", "0.5", "1",
        ],
    ),
    q(
        "texture_distance_medium_mat",
        &["default", "0.125", "0.25", "0.375", "0.5", "0.75", "1", "2"],
    ),
    q(
        "texture_distance_low_mat",
        &["default", "0.25", "0.5", "0.75", "1", "1.5", "2", "4"],
    ),
    q(
        "texture_distance_buildings",
        &["default", "0.25", "0.5", "0.75", "1", "1.5", "2", "4"],
    ),
    q(
        "texture_distance_objects",
        &["default", "0.25", "0.5", "0.75", "1", "1.5", "2", "4"],
    ),
    q(
        "texture_distance_hd_models",
        &["default", "0.25", "0.5", "0.75", "1", "1.5", "2", "4"],
    ),
    q(
        "texture_distance_lone_hd",
        &["default", "0.25", "0.5", "0.75", "1", "1.5", "2", "4"],
    ),
    q(
        "texture_distance_distant",
        &["default", "0.5", "1", "1.5", "2", "3", "4", "8"],
    ),
    q(
        "texture_distance_far_1",
        &["default", "1", "2", "3", "4", "6", "8", "16"],
    ),
    q(
        "texture_distance_far_2",
        &["default", "2", "4", "6", "8", "12", "16", "32"],
    ),
    q(
        "texture_distance_far_3",
        &["default", "4", "8", "12", "16", "24", "32", "64"],
    ),
    q(
        "texture_distance_far_4",
        &["default", "8", "16", "24", "32", "48", "64", "128"],
    ),
    q(
        "small_cull_threshold",
        &["default", "0", "0.5", "1", "2", "4"],
    ),
    q("texture_streaming_quality", QUALITY),
    q(
        "lens_flares_screen_res_div_exponent",
        &["default", "0", "1", "2", "3", "4"],
    ),
    q("people_texture_limit", QUALITY),
    q("people_props_texture_limit", QUALITY),
    q("pom_quality", QUALITY),
    q("shadow_alpha_shadow_quality", QUALITY),
    q("shadow_alpha_tinted_shadows", ONOFF),
    q("shadow_grass_shadows", QUALITY),
    q("shadow_long_shadows", ONOFF),
    q("shadow_particle_shadows", ONOFF),
    q("shadow_soft_shadows", QUALITY),
    q("ssro_sample_count", &["default", "1", "2", "4", "8"]),
    q("transfer_queues_enabled", ONOFF),
    q("tree_quality", QUALITY),
    q("tree_tessellation_enabled", ONOFF),
    q("imposter_quality", QUALITY),
    q(
        "vehicle_lod_bias",
        &["default", "-1", "-0.5", "0", "0.5", "1"],
    ),
    q("vehicle_texture_limit", QUALITY),
    q(
        "vehicle_hd_count",
        &["default", "0", "1", "2", "3", "4", "6", "8"],
    ),
    q("volumetrics_lighting_quality", QUALITY),
    q("volumetrics_raymarch_resolution_unclamped", ONOFF),
    q("water_lighting_quality", QUALITY),
    q(
        "water_reflection_res_x",
        &["default", "256", "512", "1024", "2048"],
    ),
    q(
        "water_reflection_res_y",
        &["default", "128", "256", "512", "1024"],
    ),
    q("water_reflection_ssr", ONOFF),
    q("water_simulation_quality", QUALITY),
    q("water_surface_wave_sim_quality", QUALITY),
    q("water_tessellation_quality", QUALITY),
    q("weapon_texture_limit", QUALITY),
    q(
        "world_height_shadow_quality",
        &["default", "0", "1", "2", "3"],
    ),
    q("map_msaa", ONOFF),
    q("vrs_enabled", ONOFF),
    q("timecycle_quality", QUALITY),
    q(
        "texture_level_bias",
        &["default", "-2", "-1", "-0.5", "0", "0.5", "1"],
    ),
];

/// The native program's own rows (its `settings.ini`): the keys and words it
/// reads. The values offered are the file's own list when it has one
/// ([`IniDoc::listed_values`]); these are for a file that is not there yet.
/// Its `untested` section holds the title's keys of [`SETTINGS`].
pub const NATIVE_SETTINGS: &[Setting] = &[
    s(
        "resolution",
        Group::Display,
        &[
            "default",
            "3840x2160",
            "3440x1440",
            "2560x1440",
            "1920x1080",
            "1664x936",
            "1280x720",
        ],
        "default",
        false,
    ),
    s(
        "display_mode",
        Group::Display,
        &["default", "borderless", "windowed"],
        "default",
        false,
    ),
    s(
        "frame_rate",
        Group::Display,
        &[
            "default",
            "20",
            "30",
            "40",
            "60",
            "120",
            "144",
            "240",
            "unlimited",
        ],
        "default",
        false,
    ),
    s("hdr", Group::Display, ONOFF, "default", false),
    // `default` and `off` are both the title's own upscaler (TAAU).
    s(
        "upscaler",
        Group::Upscaling,
        &["default", "off", "fsr", "xess", "dlss"],
        "off",
        true,
    ),
    s(
        "upscaler_mode",
        Group::Upscaling,
        &[
            "default",
            "native",
            "ultra quality",
            "quality",
            "balanced",
            "performance",
            "ultra performance",
        ],
        "default",
        true,
    ),
    s(
        "upscaler_sharpening",
        Group::Upscaling,
        &[
            "default", "off", "0.1", "0.2", "0.3", "0.4", "0.5", "0.6", "0.7", "0.8", "0.9", "1",
        ],
        "off",
        true,
    ),
    s(
        "upscaler_sharpener",
        Group::Upscaling,
        &["default", "rcas", "cas", "nis"],
        "default",
        true,
    ),
    s("fsr4_int8", Group::Upscaling, ONOFF, "default", true),
    s(
        "frame_generation",
        Group::FrameGeneration,
        &["default", "off", "2x", "3x", "4x", "5x", "6x"],
        "off",
        true,
    ),
    s(
        "frame_generator",
        Group::FrameGeneration,
        &["default", "dlss", "fsr", "xess", "mvfg", "ditto"],
        "default",
        false,
    ),
    s(
        "frame_warp",
        Group::FrameGeneration,
        &["default", "off", "on"],
        "off",
        true,
    ),
    s(
        "reflex",
        Group::Latency,
        &["default", "off", "on", "boost"],
        "default",
        false,
    ),
    s(
        "texture_detail",
        Group::Picture,
        &["default", "full", "1 level down", "2 levels down"],
        "full",
        true,
    ),
    s("motion_blur", Group::Picture, ONOFF, "default", true),
    s("depth_of_field", Group::Picture, ONOFF, "default", true),
    s("vignette", Group::Picture, ONOFF, "default", true),
    s("aim_vignette", Group::Picture, ONOFF, "default", true),
    s("heat_haze", Group::Picture, ONOFF, "default", true),
    s("lens_flare", Group::Picture, ONOFF, "default", true),
    s(
        "exposure",
        Group::Picture,
        &[
            "default", "-1.0", "-0.5", "-0.25", "0.0", "+0.25", "+0.5", "+1.0",
        ],
        "default",
        true,
    ),
    s(
        "draw_distance",
        Group::World,
        &[
            "default", "20%", "30%", "40%", "50%", "60%", "70%", "80%", "90%", "100%", "125%",
            "150%",
        ],
        "default",
        true,
    ),
    s("crowd_density", Group::World, DENSITY, "default", true),
    s("traffic_density", Group::World, DENSITY, "default", true),
    s(
        "ray_tracing",
        Group::RayTracing,
        &["default", "hardware", "software", "off"],
        "default",
        true,
    ),
    // ---- The rest of its settings table (`default` = its own). ----
    own(
        "sync_interval",
        Group::Display,
        &["default", "1", "2", "3", "4"],
    ),
    own(
        "adapter",
        Group::Display,
        &["default", "#1", "#2", "#3", "#4"],
    ),
    own(
        "aspect_ratio",
        Group::Display,
        &["default", "16:9", "16:10", "21:9", "32:9", "4:3"],
    ),
    pic(
        "supersampling",
        Group::Display,
        &["default", "off", "1.25", "1.5", "2"],
    ),
    own("stretch", Group::Display, ONOFF),
    own("pause_bars", Group::Display, ONOFF),
    own("cutscene_bars", Group::Display, ONOFF),
    own(
        "hud_placement",
        Group::Display,
        &["default", "centered", "screen edges"],
    ),
    own(
        "hud_scale",
        Group::Display,
        &["default", "50%", "75%", "100%", "125%", "150%"],
    ),
    own(
        "panel_scale",
        Group::Display,
        &[
            "default", "50%", "60%", "70%", "75%", "80%", "90%", "100%", "110%", "120%", "125%",
            "130%", "140%", "150%", "200%", "250%",
        ],
    ),
    own("panel_side", Group::Display, &["default", "left", "right"]),
    pic(
        "scaling_mode",
        Group::Upscaling,
        &[
            "default", "1/1", "1/2", "2/3", "3/4", "4/5", "5/6", "7/8", "9/10", "11/12", "14/15",
            "29/30",
        ],
    ),
    pic(
        "dlss_preset",
        Group::Upscaling,
        &["default", "k", "j", "m", "l"],
    ),
    pic("ray_reconstruction", Group::Upscaling, ONOFF),
    pic("rr_preset", Group::Upscaling, &["default", "d", "e"]),
    pic("neural_rendering", Group::Upscaling, ONOFF),
    pic(
        "neural_rendering_scale",
        Group::Upscaling,
        &["default", "100%", "75%", "50%"],
    ),
    pic(
        "mip_bias",
        Group::Upscaling,
        &[
            "default",
            "off",
            "auto",
            "auto-soft",
            "-3",
            "-2.75",
            "-2.5",
            "-2.25",
            "-2",
            "-1.75",
            "-1.5",
            "-1.25",
            "-1",
            "-0.75",
            "-0.5",
            "-0.25",
            "0.25",
            "0.5",
            "0.75",
            "1",
        ],
    ),
    pic("taa", Group::Upscaling, &["default", "0", "1", "2"]),
    own(
        "frame_warp_reach",
        Group::FrameGeneration,
        &["default", "1.0°", "1.5°", "1.9°", "2.5°", "3.0°", "4.0°"],
    ),
    own("fsr_fg_swapchain", Group::FrameGeneration, ONOFF),
    own("antilag2", Group::Latency, ONOFF),
    own(
        "pace",
        Group::Latency,
        &["default", "off", "auto", "1", "2", "4"],
    ),
    own("nvapi_cvv", Group::Latency, ONOFF),
    pic("dark_edges", Group::Picture, ONOFF),
    pic("screen_overlay", Group::Picture, ONOFF),
    pic(
        "darkening_strength",
        Group::Picture,
        &["default", "custom", "0%", "25%", "50%", "75%", "100%"],
    ),
    pic(
        "motion_blur_limit",
        Group::Picture,
        &["default", "4", "8", "12", "16", "24", "32"],
    ),
    pic(
        "motion_blur_scale",
        Group::Picture,
        &["default", "0.25", "0.5", "0.75", "1", "1.5", "2"],
    ),
    pic("gamma", Group::Picture, GAMMA),
    pic(
        "shadow_lift",
        Group::Picture,
        &[
            "default", "off", "10%", "20%", "30%", "40%", "50%", "60%", "70%", "80%", "90%", "100%",
        ],
    ),
    pic("first_person", Group::Picture, ONOFF),
    pic("first_person_fov", Group::Picture, FOV),
    pic("cull_area", Group::Picture, ONOFF),
    pic(
        "colour_strength",
        Group::Picture,
        &[
            "default", "100%", "0%", "50%", "75%", "90%", "110%", "125%", "150%",
        ],
    ),
    pic(
        "yellow_cast",
        Group::Picture,
        &["default", "off", "25%", "50%", "75%", "100%"],
    ),
    // PegasusVI's time-of-day dials (the console's unless chosen).
    pic(
        "tc_chromatic_aberration",
        Group::Picture,
        &["default", "0%", "25%", "50%", "75%"],
    ),
    pic("tc_smooth_slod_fade", Group::World, TC_LEVEL),
    pic("tc_crystal_water", Group::World, TC_LEVEL),
    pic(
        "weather",
        Group::World,
        &["default", "game", "rain", "varied"],
    ),
    pic("distant_rt_shadows", Group::RayTracing, ONOFF),
    pic("water_light", Group::RayTracing, ONOFF),
    pic(
        "leave_out",
        Group::RayTracing,
        &["default", "run", "left out"],
    ),
    pic(
        "light_estimate",
        Group::RayTracing,
        &["default", "off", "0.8", "1", "0.5"],
    ),
    pic("neutral_probe", Group::RayTracing, ONOFF),
    pic("reflection_estimate", Group::RayTracing, ONOFF),
    pic(
        "fog_cap",
        Group::RayTracing,
        &["default", "1", "0.5", "0.6", "0.75", "1.5", "2", "no cap"],
    ),
    pic(
        "mirror_light",
        Group::RayTracing,
        &["default", "1", "off", "2", "4"],
    ),
    pic("tc_rt_reflection_roughness", Group::RayTracing, TC_LEVEL),
    pic("tc_gi_probe_bounce", Group::RayTracing, TC_LEVEL),
    pic("tc_rt_bvh_distance", Group::RayTracing, TC_LEVEL),
    q("desired_fps", &["default", "30", "40", "60"]),
    q("graphics_quality_preset", &["default", "0", "1", "2", "3"]),
    q(
        "sharpen_intensity",
        &[
            "default", "0", "0.25", "0.5", "0.75", "1", "1.25", "1.5", "2",
        ],
    ),
    q(
        "texture_upgrades_a_frame",
        &["default", "1", "2", "5", "10", "20", "40"],
    ),
    own("skip_start", Group::Program, ONOFF),
    own(
        "dark_title",
        Group::Program,
        &["default", "off", "on", "auto"],
    ),
    own("keep_awake", Group::Program, ONOFF),
    own(
        "pause_idle",
        Group::Program,
        &["default", "off", "1 min", "5 min"],
    ),
    own("record_side", Group::Program, ONOFF),
    // (A folder of this PC: never in a share code, so with the display's rows.)
    own(
        "screenshot_folder",
        Group::Display,
        &["default", "csr", "pictures", "captures"],
    ),
    own(
        "dsp_gain",
        Group::Program,
        &["default", "100%", "150%", "200%", "300%", "400%"],
    ),
    own("alert_frames", Group::Program, ONOFF),
    own("alert_vram", Group::Program, ONOFF),
    own("alert_shaders", Group::Program, ONOFF),
    own("alert_hitches", Group::Program, ONOFF),
    own("alert_integrity", Group::Program, ONOFF),
    own("alert_runtime", Group::Program, ONOFF),
    own("left_stick_sensitivity", Group::Controller, STICK_SCALES),
    own("left_stick_curve", Group::Controller, STICK_CURVES),
    own("right_stick_sensitivity", Group::Controller, STICK_SCALES),
    own("right_stick_curve", Group::Controller, STICK_CURVES),
];

/// Every row: the program's own, then the title's keys.
pub fn all() -> impl Iterator<Item = &'static Setting> {
    NATIVE_SETTINGS.iter().chain(SETTINGS)
}

/// The values a row offers: the file's own list for it when the file has
/// one, else the built-in list.
pub fn offered(setting: &Setting, doc: &IniDoc) -> Vec<String> {
    doc.listed_values(setting.key)
        .unwrap_or_else(|| setting.values.iter().map(|v| v.to_string()).collect())
}

/// The row `key` (`None` for a key the program has no row for).
pub fn find(key: &str) -> Option<&'static Setting> {
    all().find(|s| s.key == key)
}

/// [`Setting::current`] as the program reads it: `default` is its own
/// value, the console's, read as the row's fair value (its `upscaler =
/// default` is the title's own upscaler, as `off`).
pub fn current_of(setting: &Setting, doc: &IniDoc) -> String {
    let v = setting.current(doc);
    if v == "default" {
        setting.fair.to_string()
    } else {
        v
    }
}

/// The value of `key` as the program reads it: its row's ([`current_of`]),
/// or the file's word for a key it has no row for.
pub fn value_of(key: &str, doc: &IniDoc) -> String {
    match find(key) {
        Some(s) => current_of(s, doc),
        None => doc.value(key),
    }
}

impl Setting {
    /// The value now: what the file says, read as the engine reads it
    /// (`default` when missing), mapped to `fair` when the file holds
    /// nothing for a setting whose engine default is not the fair one.
    pub fn current(&self, doc: &IniDoc) -> String {
        let v = doc.value(self.key);
        // Older files wrote a sharpening of 0 for "off".
        if self.key == "upscaler_sharpening" && v.parse::<f32>().is_ok_and(|x| x == 0.0) {
            return "off".into();
        }
        v
    }

    /// The value differs from the fair one.
    pub fn changed_from_fair(&self, value: &str) -> bool {
        value != self.fair
    }

    pub fn title_key(&self) -> String {
        format!("gfx.{}", self.key)
    }
    pub fn desc_key(&self) -> String {
        format!("gfx.{}.desc", self.key)
    }
}

/// The rows the file sets away from the console's picture, as
/// `(key, value)`: what "At a glance" lists as picture changes.
pub fn picture_changes(doc: &IniDoc) -> Vec<(&'static str, String)> {
    all()
        .filter(|s| s.picture)
        .filter_map(|s| {
            let v = s.current(doc);
            // `default` is the program's own value: the console's for its rows.
            (s.changed_from_fair(&v) && v != "default" && !(s.key == "upscaler" && v == "off"))
                .then_some((s.key, v))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_native_rows_offer_their_fair_values_and_the_files_own_list() {
        for s in NATIVE_SETTINGS {
            assert!(s.values.contains(&s.fair), "{}", s.key);
            assert!(
                s.section == "picture" || s.group == Group::GameQuality,
                "{}",
                s.key
            );
            assert_eq!(s.values[0], "default", "{}", s.key);
        }
        for s in SETTINGS {
            assert_eq!(s.section, "untested", "{}", s.key);
        }
        assert!(find("shadow_soft_shadows").is_some() && find("antilag2").is_some());
        assert!(find("draw_scale").is_none());
        let doc = IniDoc::parse(
            "[picture]\n; Frame generation.\n; Values: default, off, 2x, 3x. Takes effect at once.\nframe_generation = 2x\n",
        );
        let fg = NATIVE_SETTINGS
            .iter()
            .find(|s| s.key == "frame_generation")
            .unwrap();
        assert_eq!(offered(fg, &doc), ["default", "off", "2x", "3x"]);
        let up = NATIVE_SETTINGS
            .iter()
            .find(|s| s.key == "upscaler")
            .unwrap();
        assert!(
            offered(up, &doc).contains(&"xess".to_string()),
            "no list: built in"
        );
    }

    #[test]
    fn a_players_file_lists_its_picture_changes() {
        let doc = IniDoc::parse(
            "[picture]\nupscaler = fsr\nupscaler_mode = quality\nframe_rate = 30\nvignette = off\n[untested]\nshadow_soft_shadows = high\n",
        );
        let c: Vec<&str> = picture_changes(&doc).into_iter().map(|(k, _)| k).collect();
        assert!(c.contains(&"upscaler") && c.contains(&"vignette"), "{c:?}");
        assert!(c.contains(&"shadow_soft_shadows"), "{c:?}");
        // The frame cap is a preference, not a picture change; `default` and the title's own
        // upscaler are the console's.
        assert!(!c.contains(&"frame_rate"));
        assert!(picture_changes(&IniDoc::default()).is_empty());
        assert!(picture_changes(&IniDoc::parse("[picture]\nupscaler = off\n")).is_empty());
        assert_eq!(
            value_of("upscaler", &IniDoc::default()),
            find("upscaler").unwrap().fair
        );
    }

    /// Every row of the program's settings table (csr-dev `merged/main`
    /// 12-25) is offered here or named where it is.
    #[test]
    fn every_row_of_the_program_has_its_place() {
        const NATIVE_TABLE: &[&str] = &[
            "resolution",
            "display_mode",
            "hdr",
            "frame_rate",
            "upscaler",
            "upscaler_mode",
            "upscaler_sharpening",
            "upscaler_sharpener",
            "ray_reconstruction",
            "rr_preset",
            "dlss_preset",
            "fsr4_int8",
            "neural_rendering",
            "neural_rendering_scale",
            "hud_placement",
            "hud_scale",
            "exposure",
            "frame_generation",
            "frame_generator",
            "reflex",
            "frame_warp",
            "frame_warp_reach",
            "nvapi_cvv",
            "texture_detail",
            "depth_of_field",
            "first_person",
            "first_person_fov",
            "vignette",
            "aim_vignette",
            "dark_edges",
            "heat_haze",
            "ray_tracing",
            "hw_rt_host",
            "hw_rt_positions",
            "hw_rt_compact",
            "distant_rt_shadows",
            "shadow_lift",
            "water_light",
            "leave_out",
            "light_estimate",
            "neutral_probe",
            "reflection_estimate",
            "fog_cap",
            "mirror_light",
            "mip_bias",
            "darkening_strength",
            "screen_overlay",
            "lens_flare",
            "weather",
            "draw_distance",
            "crowd_density",
            "traffic_density",
            "scaling_mode",
            "taa",
            "motion_blur",
            "motion_blur_limit",
            "motion_blur_scale",
            "gamma",
            "sync_interval",
            "panel_scale",
            "panel_side",
            "desired_fps",
            "graphics_quality_preset",
            "texture_upgrades_a_frame",
            "sharpen_intensity",
            "adapter",
            "pace",
            "skip_intro",
            "skip_start",
            "dark_title",
            "keep_awake",
            "pause_idle",
            "record_side",
            "screenshot_folder",
            "dsp_gain",
            "aspect_ratio",
            "supersampling",
            "stretch",
            "pause_bars",
            "cutscene_bars",
            "preload_workers",
            "xell_tick",
            "left_stick_sensitivity",
            "left_stick_curve",
            "right_stick_sensitivity",
            "right_stick_curve",
            "perf_alerts",
            "alert_frames",
            "alert_vram",
            "alert_shaders",
            "alert_hitches",
            "alert_integrity",
            "fsr_fg_swapchain",
            "antilag2",
            "cull_area",
            "photo_export",
            "photo_location",
            "ds_speaker",
            "ds_speaker_gain",
            "ds_police_radio",
        ];
        // Rows offered elsewhere: the Options page (intro, alerts, photos,
        // pad speaker), the Shaders page (its compile threads), and rows of
        // one choice (nothing to choose: the native program has one way).
        const ELSEWHERE: &[&str] = &[
            "skip_intro",
            "perf_alerts",
            "photo_export",
            "photo_location",
            "ds_speaker",
            "ds_speaker_gain",
            "ds_police_radio",
            "preload_workers",
            "hw_rt_host",
            "hw_rt_positions",
            "hw_rt_compact",
            // An option (LARP_XELL_TICK, which wins over the row).
            "xell_tick",
        ];
        for k in NATIVE_TABLE {
            assert!(
                find(k).is_some() || ELSEWHERE.contains(k),
                "{k}: a native row the launcher does not offer"
            );
        }
    }
}
