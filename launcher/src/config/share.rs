//! Settings share codes: a short text that carries the picture settings
//! and options a player changed from the defaults, to paste on another PC.
//!
//! Format (before the base32 text): `format (1 byte) | version (3 bytes: the
//! launcher's) | card family (1 byte) | item count (varint) | items | the
//! first 4 bytes of SHA-256 of everything before`. An item is `key (varint,
//! its place in [`TABLE`]) | value (1 byte)`. The text is Crockford base32 in
//! groups of five behind the prefix [`PREFIX`]; case, spaces, dashes and the
//! look-alike letters are forgiven. Nothing is compressed and nothing is
//! sent anywhere.
//!
//! What a code carries: the console, the picture settings of the engine's
//! file, the options and the native program's "My profile" (whether it is
//! used, and its fields), only where they differ from a fresh config. It
//! never carries the language, the resolution, the frame cap, HDR levels,
//! folders, any path or a pad's own mapping: those keys are not in
//! [`TABLE`] (the profile's resolution, frame cap, SDL folder and pad
//! mapping stay on the PC they were set on).
//!
//! A pasted code is hostile input: it is size-limited, its checksum is
//! checked, and every key and value must be in the table and in range (an
//! unknown key rejects the whole code); only then is a preview built, and
//! nothing changes before the player applies the preview.
//!
//! [`TABLE`] and each setting's value list are append-only: a new key goes
//! at the end, an old one is never moved or removed.

use sha2::{Digest, Sha256};

use super::graphics;
use super::options::{self, OptionDef};
use super::profile;
use super::{Choice, Console, Settings};
use crate::engine::ini::IniDoc;
use crate::system::{GpuFamily, Hardware};

/// The text every code starts with.
pub const PREFIX: &str = "SC1-";
const FORMAT: u8 = 2;
/// A longer pasted text is not read.
pub const MAX_INPUT: usize = 16 * 1024;
/// More items than this is not a code.
pub const MAX_ITEMS: usize = 512;

/// Every key a code may carry: `console`, `g:<key>` (the title's own
/// quality and ray-tracing keys), `o:<option id>`, `p:<profile field>`,
/// `n:<key>` (the program's own rows); a value is its place in that row's
/// list.
pub const TABLE: &[&str] = &[
    "console",
    "g:rt_directional_shadows",
    "g:rt_local_shadows",
    "g:rt_lod_light_shadows",
    "g:rt_dynamic_shadows",
    "g:directional_shadow_quality",
    "g:global_illumination_quality",
    "g:lighting_quality",
    "g:local_shadow_quality",
    "g:mirror_quality",
    "g:particle_quality",
    "g:reflection_quality",
    "g:subsurface_scatter_quality",
    "g:tessellation",
    "g:texture_quality",
    "g:volumetrics_quality",
    "g:water_quality",
    "g:async_compute_enabled",
    "g:alpha_transmission",
    "g:bvh_quality",
    "g:damage_models_enabled",
    "g:decal_quality",
    "g:decoration_texture_shift",
    "g:deepsurface_quality",
    "g:directional_screen_space_shadow_quality",
    "g:fur_display_quality",
    "g:grass_lod",
    "g:hair_gpu_memory_budget",
    "g:hair_simulation_quality",
    "g:object_detail_distance",
    "g:texture_distance_all",
    "g:texture_distance_high_mat",
    "g:texture_distance_medium_mat",
    "g:texture_distance_low_mat",
    "g:texture_distance_buildings",
    "g:texture_distance_objects",
    "g:texture_distance_hd_models",
    "g:texture_distance_lone_hd",
    "g:texture_distance_distant",
    "g:texture_distance_far_1",
    "g:texture_distance_far_2",
    "g:texture_distance_far_3",
    "g:texture_distance_far_4",
    "g:small_cull_threshold",
    "g:texture_streaming_quality",
    "g:lens_flares_screen_res_div_exponent",
    "g:people_texture_limit",
    "g:people_props_texture_limit",
    "g:pom_quality",
    "g:shadow_alpha_shadow_quality",
    "g:shadow_alpha_tinted_shadows",
    "g:shadow_grass_shadows",
    "g:shadow_long_shadows",
    "g:shadow_particle_shadows",
    "g:shadow_soft_shadows",
    "g:ssro_sample_count",
    "g:transfer_queues_enabled",
    "g:tree_quality",
    "g:tree_tessellation_enabled",
    "g:imposter_quality",
    "g:vehicle_lod_bias",
    "g:vehicle_texture_limit",
    "g:vehicle_hd_count",
    "g:volumetrics_lighting_quality",
    "g:volumetrics_raymarch_resolution_unclamped",
    "g:water_lighting_quality",
    "g:water_reflection_res_x",
    "g:water_reflection_res_y",
    "g:water_reflection_ssr",
    "g:water_simulation_quality",
    "g:water_surface_wave_sim_quality",
    "g:water_tessellation_quality",
    "g:weapon_texture_limit",
    "g:world_height_shadow_quality",
    "g:map_msaa",
    "g:vrs_enabled",
    "g:timecycle_quality",
    "g:texture_level_bias",
    "o:thread_layout",
    "o:recording_threads",
    "o:xell_tick",
    "o:xefg_resume",
    "o:anisotropy16",
    "o:weather_fix",
    "o:upscaler_masks",
    "o:mmcss",
    "o:job_ring",
    "o:cores_fast",
    "o:read_ahead",
    "p:use",
    "p:HUSTLER_UPSCALER",
    "p:HUSTLER_UPSCALER_SCALE",
    "p:HUSTLER_ANISO",
    "p:HUSTLER_DRAW_DISTANCE",
    "p:HUSTLER_CROWD_DENSITY",
    "p:HUSTLER_TRAFFIC_DENSITY",
    "p:HUSTLER_NO_VIGNETTE",
    "p:HUSTLER_NO_AIM_VIGNETTE",
    "p:HUSTLER_NO_HEAT_HAZE",
    "p:HUSTLER_FRAME_GENERATION",
    "p:HUSTLER_FRAME_GENERATOR",
    "p:LARP_SHIFT_SPRINT_TOGGLE",
    "p:LARP_PAD_FIRST_PERSON",
    "n:upscaler",
    "n:upscaler_mode",
    "n:upscaler_sharpening",
    "n:upscaler_sharpener",
    "n:fsr4_int8",
    "n:frame_generation",
    "n:frame_generator",
    "n:frame_warp",
    "n:reflex",
    "n:texture_detail",
    "n:motion_blur",
    "n:depth_of_field",
    "n:vignette",
    "n:aim_vignette",
    "n:heat_haze",
    "n:lens_flare",
    "n:exposure",
    "n:draw_distance",
    "n:crowd_density",
    "n:traffic_density",
    "n:ray_tracing",
    "n:scaling_mode",
    "n:dlss_preset",
    "n:ray_reconstruction",
    "n:rr_preset",
    "n:neural_rendering",
    "n:neural_rendering_scale",
    "n:mip_bias",
    "n:taa",
    "n:frame_warp_reach",
    "n:fsr_fg_swapchain",
    "n:antilag2",
    "n:pace",
    "n:nvapi_cvv",
    "n:dark_edges",
    "n:screen_overlay",
    "n:darkening_strength",
    "n:motion_blur_limit",
    "n:motion_blur_scale",
    "n:gamma",
    "n:shadow_lift",
    "n:first_person",
    "n:first_person_fov",
    "n:cull_area",
    "n:weather",
    "n:distant_rt_shadows",
    "n:water_light",
    "n:leave_out",
    "n:light_estimate",
    "n:neutral_probe",
    "n:reflection_estimate",
    "n:fog_cap",
    "n:mirror_light",
    "n:skip_start",
    "n:dark_title",
    "n:keep_awake",
    "n:pause_idle",
    "n:record_side",
    "n:dsp_gain",
    "n:alert_frames",
    "n:alert_vram",
    "n:alert_shaders",
    "n:alert_hitches",
    "n:alert_integrity",
    "n:left_stick_sensitivity",
    "n:left_stick_curve",
    "n:right_stick_sensitivity",
    "n:right_stick_curve",
    "n:desired_fps",
    "n:graphics_quality_preset",
    "n:sharpen_intensity",
    "n:texture_upgrades_a_frame",
    "p:HUSTLER_WEATHER_FIX",
    "p:HUSTLER_SUPERSAMPLING",
    "p:HUSTLER_PACE",
    "p:HUSTLER_REFLEX",
    "p:LARP_ANTILAG2",
    "p:HUSTLER_FRAME_WARP",
    "p:LARP_FSR_FG_SWAPCHAIN",
    "p:HUSTLER_SHARPENING",
    "p:HUSTLER_SHARPENER",
    "p:HUSTLER_TEXTURE_DETAIL",
    "p:row:motion_blur",
    "p:HUSTLER_DEPTH_OF_FIELD",
    "p:HUSTLER_DARK_EDGES",
    "p:HUSTLER_SCREEN_OVERLAY",
    "p:HUSTLER_LENS_FLARE",
    "p:HUSTLER_EXPOSURE",
    "p:HUSTLER_SHADOW_LIFT",
    "p:HUSTLER_FIRST_PERSON",
    "p:row:first_person_fov",
    "p:HUSTLER_HUD_SCALE",
    "p:HUSTLER_HUD_PLACEMENT",
    "p:HUSTLER_WEATHER",
    "p:HUSTLER_RAY_TRACING",
    "p:HUSTLER_DISTANT_RT_SHADOWS",
    "p:HUSTLER_WATER_LIGHT",
    "p:row:shadow_soft_shadows",
    "p:LARP_CULL_AREA",
    "p:HUSTLER_SKIP_START",
    "p:HUSTLER_PAUSE_IDLE_SECS",
    "p:HUSTLER_KEEP_AWAKE",
    "p:HUSTLER_DARK_TITLE",
    "p:HUSTLER_DSP_GAIN",
    "p:row:left_stick_sensitivity",
    "p:row:left_stick_curve",
    "p:row:right_stick_sensitivity",
    "p:row:right_stick_curve",
    "o:shadow_classify_fix",
    "o:rt_shadow_denoise_fix",
    "o:gi_disocclusion_fix",
    "o:haze_tight_history",
    "o:exact_trig",
    "o:shadow_atlas_layout",
    "o:reshade",
    "o:gpu_awake_light",
    "o:monitor",
    "o:menu_keys",
    "o:overlay_key",
    "o:dlss_keep_sr",
    "o:kept_textures",
    "o:audio_mmcss",
    "o:dstorage_shield",
    "o:dstorage_memprio",
    "o:ime_keep",
    "o:open_as_set",
    "o:no_rebar",
    "o:flight_mouse",
    "o:map_wheel_invert",
    "o:wheel_radial_panels",
    "o:gas_ramp",
    "o:smooth_steering",
    "o:ads_sensitivity",
    "o:stick_drag_range",
    "o:fsr_ray_regen",
    "o:full_reflections",
    "o:optiscaler",
    "o:hair_shadow_fix",
    "o:mip_bias_floor",
    "o:rt_experimental",
    "o:rt_ultra",
    "o:rain_linear",
    "o:rain_sky",
    "o:stream_speed_rule",
    "o:allow_taa_off",
    "o:sampler_point_mip",
    "o:dlss_mask_combine",
    "o:rr_raw",
    "o:rr_sanitize",
    "o:rr_specular_motion",
    "o:rr_water",
    "o:fg_reset_guard",
    "o:frame_warp_own",
    "o:hdr_refresh",
    "o:audio_pacer_hires",
    "o:frame_waitable_timer",
    "o:jobpool_scale",
    "o:load_hand_over",
    "o:load_poll",
    "o:title_guards",
    "o:d16_bias_off",
    "o:far_fence_off",
    "o:tree_fix_off",
    "o:reflection_tiles_off",
    "o:ultra_probe_atlas",
    "o:ultra_reflection_upscale_off",
    "o:water_full_record_off",
    "o:dlss_jitter_area",
    "o:driver_cache_trim",
    "o:bg_mode",
    "o:view_finish_guard",
    "o:fsr_rr_bypass",
    "o:fsr_rr_diffuse_hit",
    "o:fsr_rr_max_radiance",
    "o:fsr_rr_split",
    "o:fsr_rr_stability",
    "o:fsr_rr_validation",
    "o:rain_exponent",
    "o:entry_type_guard_off",
    "o:frame_batch_guard_off",
    "o:pool_full_guard_off",
    "o:node_lock_pair_off",
    "o:scene_queue_room_off",
    "o:exit_game_off",
    "o:mouse_reclaim_off",
    "o:pad_taps_off",
    "o:jobpool_log_off",
    "o:log_keep",
    "o:node_wait",
    "o:stall_watch",
    "o:stall_removed_check_off",
    "o:title_watchdog_off",
    "o:kept_seconds",
    "n:colour_strength",
    "n:yellow_cast",
    "n:tc_chromatic_aberration",
    "n:tc_smooth_slod_fade",
    "n:tc_crystal_water",
    "n:tc_rt_reflection_roughness",
    "n:tc_gi_probe_bounce",
    "n:tc_rt_bvh_distance",
    "n:alert_runtime",
];

/// The row of a `g:` key (the title's keys) or an `n:` key (the program's
/// own rows).
fn setting_of(key: &str) -> Option<&'static graphics::Setting> {
    let (list, k) = match key.split_once(':')? {
        ("g", k) => (graphics::SETTINGS, k),
        ("n", k) => (graphics::NATIVE_SETTINGS, k),
        _ => return None,
    };
    list.iter().find(|s| s.key == k)
}

/// Profile fields a code never carries: they belong to the PC (its display,
/// its folders, its pad).
pub const PROFILE_LEFT_OUT: [&str; 15] = [
    "HUSTLER_RESOLUTION",
    "HUSTLER_FRAME_RATE",
    "HUSTLER_SDL_PATH",
    "LARP_DITTOSR_PATH",
    "SDL_GAMECONTROLLERCONFIG",
    // The display's own: its window, HDR levels, refresh and shape.
    "HUSTLER_DISPLAY_MODE",
    "HUSTLER_HDR",
    "HUSTLER_HDR_PAPER_WHITE",
    "HUSTLER_HDR_MAX_NITS",
    "row:sync_interval",
    "HUSTLER_ASPECT",
    // The card's memory: this PC's card.
    "HUSTLER_CARD_BUDGET_MB",
    "HUSTLER_STREAM_BUDGET_MB",
    "HUSTLER_RAM_TRIM",
    "LARP_VRAM_RESERVE",
];

/// A profile field's value in a code: 0 not set (the preset's), else the
/// value's place in its list + 1, or the share above the minimum + 1.
fn profile_code(f: &profile::Field, value: Option<&str>) -> Option<u8> {
    let Some(v) = value else {
        return Some(0);
    };
    match f.kind {
        profile::Kind::Values(list) => list.iter().position(|x| *x == v).map(|p| p as u8 + 1),
        profile::Kind::Percent { min, .. } => {
            let n: u32 = v.trim_end_matches('%').parse().ok()?;
            u8::try_from(n.checked_sub(min)? + 1).ok()
        }
        profile::Kind::Text => None,
    }
}

/// The value a profile code stands for (`None`: not set).
fn profile_value(f: &profile::Field, code: u8) -> Option<String> {
    let at = usize::from(code.checked_sub(1)?);
    match f.kind {
        profile::Kind::Values(list) => list.get(at).map(|v| v.to_string()),
        profile::Kind::Percent { min, max } => {
            let n = min + at as u32;
            (n <= max).then(|| format!("{n}%"))
        }
        profile::Kind::Text => None,
    }
}

/// The profile field of a `p:` key (`None` for `p:use` and a field a code never carries).
fn profile_field(key: &str) -> Option<&'static profile::Field> {
    let var = key.strip_prefix("p:")?;
    if PROFILE_LEFT_OUT.contains(&var) {
        return None;
    }
    profile::field(var).filter(|f| f.kind != profile::Kind::Text)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShareError {
    /// Over [`MAX_INPUT`].
    TooLong,
    /// Not a code of this format (wrong start or a letter that is not base32).
    NotACode,
    /// Too short or cut off.
    Short,
    /// The check bytes do not match: a typo or a changed code.
    Checksum,
    /// Another (older or newer) format.
    Format,
    /// A key that is not in the table.
    UnknownKey,
    /// A value out of range for its key.
    BadValue,
    /// A key twice, too many items, or bytes left over.
    Malformed,
}

impl ShareError {
    pub fn key(self) -> &'static str {
        match self {
            ShareError::TooLong => "share.err.long",
            ShareError::NotACode => "share.err.code",
            ShareError::Short => "share.err.short",
            ShareError::Checksum => "share.err.checksum",
            ShareError::Format => "share.err.format",
            ShareError::UnknownKey => "share.err.key",
            ShareError::BadValue => "share.err.value",
            ShareError::Malformed => "share.err.malformed",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Item {
    /// Index into [`TABLE`].
    pub key: usize,
    pub value: u8,
}

/// A code's content once its checks passed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Parsed {
    pub version: [u8; 3],
    pub family: u8,
    pub items: Vec<Item>,
}

/// The card family's place in a code (never reordered).
pub fn family_code(f: GpuFamily) -> u8 {
    match f {
        GpuFamily::Unknown => 0,
        GpuFamily::Rtx20 => 1,
        GpuFamily::Rtx30 => 2,
        GpuFamily::Rtx40 => 3,
        GpuFamily::Rtx50 => 4,
        GpuFamily::NvidiaOld => 5,
        GpuFamily::Rdna2 => 6,
        GpuFamily::Rdna3 => 7,
        GpuFamily::Rdna4 => 8,
        GpuFamily::AmdOther => 9,
        GpuFamily::ArcB => 10,
        GpuFamily::ArcA => 11,
        GpuFamily::IntelOther => 12,
    }
}

/// The launcher's own version, three bytes.
pub fn own_version() -> [u8; 3] {
    let mut out = [0u8; 3];
    for (slot, part) in out.iter_mut().zip(env!("CARGO_PKG_VERSION").split('.')) {
        *slot = part.parse().unwrap_or(0);
    }
    out
}

// ---- base32 and varint ------------------------------------------------

const ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

fn base32(bytes: &[u8]) -> String {
    let mut out = String::new();
    let (mut acc, mut bits) = (0u32, 0u32);
    for &b in bytes {
        acc = (acc << 8) | u32::from(b);
        bits += 8;
        while bits >= 5 {
            bits -= 5;
            out.push(ALPHABET[((acc >> bits) & 31) as usize] as char);
        }
    }
    if bits > 0 {
        out.push(ALPHABET[((acc << (5 - bits)) & 31) as usize] as char);
    }
    out
}

fn unbase32(text: &str) -> Option<Vec<u8>> {
    let (mut acc, mut bits) = (0u32, 0u32);
    let mut out = Vec::new();
    for c in text.chars() {
        let c = match c {
            'O' => '0',
            'I' | 'L' => '1',
            c => c,
        };
        let v = ALPHABET.iter().position(|&a| a as char == c)? as u32;
        acc = (acc << 5) | v;
        bits += 5;
        if bits >= 8 {
            bits -= 8;
            out.push(((acc >> bits) & 0xff) as u8);
        }
    }
    // The padding bits are zero.
    if acc & ((1 << bits) - 1) != 0 {
        return None;
    }
    Some(out)
}

fn put_varint(out: &mut Vec<u8>, mut v: usize) {
    while v >= 0x80 {
        out.push((v & 0x7f) as u8 | 0x80);
        v >>= 7;
    }
    out.push(v as u8);
}

fn get_varint(bytes: &[u8], at: &mut usize) -> Option<usize> {
    let mut v = 0usize;
    for shift in [0, 7, 14] {
        let b = *bytes.get(*at)?;
        *at += 1;
        v |= usize::from(b & 0x7f) << shift;
        if b & 0x80 == 0 {
            return Some(v);
        }
    }
    None
}

fn check_bytes(body: &[u8]) -> [u8; 4] {
    let d = Sha256::digest(body);
    [d[0], d[1], d[2], d[3]]
}

/// The text for these items.
pub fn pack(version: [u8; 3], family: u8, items: &[Item]) -> String {
    let mut b = vec![FORMAT, version[0], version[1], version[2], family];
    put_varint(&mut b, items.len());
    for i in items {
        put_varint(&mut b, i.key);
        b.push(i.value);
    }
    let c = check_bytes(&b);
    b.extend(c);
    let text = base32(&b);
    let groups: Vec<&str> = text
        .as_bytes()
        .chunks(5)
        .map(|c| std::str::from_utf8(c).unwrap_or(""))
        .collect();
    format!("{PREFIX}{}", groups.join("-"))
}

// ---- values of the table's keys ---------------------------------------

/// The value a key holds now, in the code's one-byte form (`None` when the
/// key is not known or not present in this build).
fn current_value(key: &str, settings: &Settings, doc: &IniDoc) -> Option<u8> {
    if key == "console" {
        return Console::ALL
            .iter()
            .position(|c| *c == settings.console)
            .map(|p| p as u8);
    }
    if let Some(s) = setting_of(key) {
        // (The program's `default` is its own value: the row's fair one.)
        let mut now = graphics::current_of(s, doc);
        // A key the file does not hold reads as the fair value when the
        // setting has no "default" of its own.
        if now == "default" && !s.values.contains(&"default") {
            now = s.fair.to_string();
        }
        return s.values.iter().position(|v| *v == now).map(|p| p as u8);
    }
    if key == "p:use" {
        return Some(u8::from(settings.profile_on));
    }
    if let Some(f) = profile_field(key) {
        return profile_code(f, settings.profile.get(f.var).map(String::as_str));
    }
    let o = options::find(key.strip_prefix("o:")?)?;
    Some(option_value(settings, o))
}

/// 0 off, 1 on, 2 + the choice's place for a choice option.
fn option_value(settings: &Settings, o: &OptionDef) -> u8 {
    if !settings.is_on(o.id) {
        return 0;
    }
    match settings.choice_of(o.id) {
        Some(c) => 2 + o.choices.iter().position(|(id, _)| *id == c).unwrap_or(0) as u8,
        None => 1,
    }
}

/// The value a fresh config holds for a key.
fn default_value(key: &str) -> Option<u8> {
    if key == "console" {
        return current_value(key, &Settings::default(), &IniDoc::default());
    }
    if let Some(s) = setting_of(key) {
        return s.values.iter().position(|v| *v == s.fair).map(|p| p as u8);
    }
    if key.starts_with("p:") {
        // A fresh config uses no profile and has none.
        return (key == "p:use" || profile_field(key).is_some()).then_some(0);
    }
    let o = options::find(key.strip_prefix("o:")?)?;
    Some(option_value(&Settings::default(), o))
}

/// Whether `value` is in range for `key`.
fn valid(key: &str, value: u8) -> bool {
    if key == "console" {
        return usize::from(value) < Console::ALL.len();
    }
    if key.starts_with("g:") || key.starts_with("n:") {
        return setting_of(key).is_some_and(|s| usize::from(value) < s.values.len());
    }
    if key == "p:use" {
        return value < 2;
    }
    if let Some(f) = profile_field(key) {
        return value == 0 || profile_value(f, value).is_some();
    }
    match key.strip_prefix("o:").and_then(options::find) {
        Some(o) => usize::from(value) < 2 + o.choices.len(),
        None => false,
    }
}

/// The code for the settings now: what differs from a fresh config.
pub fn encode(settings: &Settings, doc: &IniDoc, hw: &Hardware) -> String {
    let mut items = Vec::new();
    for (i, key) in TABLE.iter().enumerate() {
        let (Some(now), Some(def)) = (current_value(key, settings, doc), default_value(key)) else {
            continue;
        };
        if now != def {
            items.push(Item { key: i, value: now });
        }
    }
    pack(own_version(), family_code(hw.gpu_family), &items)
}

/// Reads and checks a code. Anything wrong rejects the whole code.
pub fn decode(text: &str) -> Result<Parsed, ShareError> {
    if text.len() > MAX_INPUT {
        return Err(ShareError::TooLong);
    }
    let clean: String = text
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '-')
        .collect::<String>()
        .to_uppercase();
    let payload = clean
        .strip_prefix(&PREFIX.replace('-', ""))
        .ok_or(ShareError::NotACode)?;
    let bytes = unbase32(payload).ok_or(ShareError::NotACode)?;
    if bytes.len() < 5 + 1 + 4 {
        return Err(ShareError::Short);
    }
    let (body, check) = bytes.split_at(bytes.len() - 4);
    if check_bytes(body) != check {
        return Err(ShareError::Checksum);
    }
    if body[0] != FORMAT {
        return Err(ShareError::Format);
    }
    let version = [body[1], body[2], body[3]];
    let family = body[4];
    let mut at = 5;
    let count = get_varint(body, &mut at).ok_or(ShareError::Short)?;
    if count > MAX_ITEMS {
        return Err(ShareError::Malformed);
    }
    let mut items: Vec<Item> = Vec::with_capacity(count);
    for _ in 0..count {
        let key = get_varint(body, &mut at).ok_or(ShareError::Short)?;
        let value = *body.get(at).ok_or(ShareError::Short)?;
        at += 1;
        let name = TABLE.get(key).ok_or(ShareError::UnknownKey)?;
        if !valid(name, value) {
            return Err(ShareError::BadValue);
        }
        if items.iter().any(|i| i.key == key) {
            return Err(ShareError::Malformed);
        }
        items.push(Item { key, value });
    }
    if at != body.len() {
        return Err(ShareError::Malformed);
    }
    Ok(Parsed {
        version,
        family,
        items,
    })
}

// ---- the preview and its application ----------------------------------

/// What a line changes.
#[derive(Debug, Clone, Copy)]
pub enum Target {
    Console,
    Setting(&'static graphics::Setting),
    Option(&'static OptionDef),
    /// Whether "My profile" is used.
    ProfileUse,
    /// A field of "My profile" (`from`/`to` empty: the preset's own).
    Profile(&'static profile::Field),
}

/// One change a code would make.
#[derive(Debug, Clone)]
pub struct Line {
    pub target: Target,
    /// The value now and the value in the code, as words.
    pub from: String,
    pub to: String,
    /// Changes the picture from the console's.
    pub picture: bool,
    /// Prepares the shaders again (a shader-keyed option turned on or off).
    pub shaders: bool,
    /// Gives up a gate or is an unproven shortcut.
    pub risky: bool,
    /// An option that is not offered on this card (skipped when applied).
    pub not_here: bool,
    item: Item,
}

#[derive(Debug, Clone)]
pub struct Preview {
    pub version: [u8; 3],
    /// The code was made for another card family than this one.
    pub other_card: bool,
    pub lines: Vec<Line>,
}

fn option_words(o: &OptionDef, v: u8) -> String {
    match v {
        0 => "off".into(),
        1 => "on".into(),
        n => o
            .choices
            .get(usize::from(n) - 2)
            .map(|(id, _)| (*id).to_string())
            .unwrap_or_default(),
    }
}

/// The changes `parsed` would make to these settings; items that already
/// hold the value are left out.
pub fn preview(parsed: &Parsed, settings: &Settings, doc: &IniDoc, hw: &Hardware) -> Preview {
    let mut lines = Vec::new();
    for item in &parsed.items {
        let key = TABLE[item.key];
        let Some(now) = current_value(key, settings, doc) else {
            continue;
        };
        if now == item.value {
            continue;
        }
        let line = if key == "console" {
            Line {
                target: Target::Console,
                from: Console::ALL[usize::from(now)].key().to_string(),
                to: Console::ALL[usize::from(item.value)].key().to_string(),
                picture: true,
                shaders: false,
                risky: false,
                not_here: false,
                item: *item,
            }
        } else if let Some(s) = setting_of(key) {
            let to = s.values[usize::from(item.value)];
            Line {
                target: Target::Setting(s),
                from: s.values[usize::from(now)].to_string(),
                to: to.to_string(),
                picture: s.picture && to != s.fair,
                shaders: false,
                risky: false,
                not_here: false,
                item: *item,
            }
        } else if key == "p:use" {
            Line {
                target: Target::ProfileUse,
                from: now.to_string(),
                to: item.value.to_string(),
                picture: false,
                shaders: false,
                risky: false,
                not_here: false,
                item: *item,
            }
        } else if let Some(f) = profile_field(key) {
            let to = profile_value(f, item.value);
            Line {
                target: Target::Profile(f),
                from: profile_value(f, now).unwrap_or_default(),
                to: to.clone().unwrap_or_default(),
                picture: f.picture && to.is_some(),
                // (No field changes what is translated: the screen effects are the engine's own.)
                shaders: false,
                risky: f.frame_generation && to.is_some(),
                not_here: false,
                item: *item,
            }
        } else if let Some(o) = key.strip_prefix("o:").and_then(options::find) {
            let on = item.value > 0;
            Line {
                target: Target::Option(o),
                from: option_words(o, now),
                to: option_words(o, item.value),
                picture: on && o.picture,
                shaders: o.keyed,
                risky: on && o.tier.is_risky(),
                not_here: on && !o.available(hw),
                item: *item,
            }
        } else {
            continue;
        };
        lines.push(line);
    }
    Preview {
        version: parsed.version,
        other_card: parsed.family != 0
            && hw.gpu_family != GpuFamily::Unknown
            && parsed.family != family_code(hw.gpu_family),
        lines,
    }
}

impl Preview {
    /// The `settings.ini` changes: `(section, key, value)`.
    pub fn ini_changes(&self) -> Vec<(&'static str, &'static str, &'static str)> {
        self.lines
            .iter()
            .filter_map(|l| match l.target {
                Target::Setting(s) => Some((s.section, s.key, s.values[usize::from(l.item.value)])),
                _ => None,
            })
            .collect()
    }

    /// The console the code asks for, when it changes.
    pub fn console(&self) -> Option<Console> {
        self.lines
            .iter()
            .find(|l| matches!(l.target, Target::Console))
            .map(|l| Console::ALL[usize::from(l.item.value)])
    }

    /// Whether any line prepares the shaders again, changes the picture or
    /// is risky.
    pub fn any_shaders(&self) -> bool {
        self.lines.iter().any(|l| l.shaders && !l.not_here)
    }

    /// Sets "My profile" as the preview has it: its use and its fields.
    pub fn apply_profile(&self, settings: &mut Settings) {
        for l in &self.lines {
            match l.target {
                Target::ProfileUse => settings.profile_on = l.item.value == 1,
                Target::Profile(f) => {
                    let v = profile_value(f, l.item.value);
                    profile::set(&mut settings.profile, f.var, v.as_deref());
                }
                _ => {}
            }
        }
    }

    /// Turns the options of the preview on or off (not the ones this card
    /// does not offer).
    pub fn apply_options(&self, settings: &mut Settings) {
        for l in &self.lines {
            let Target::Option(o) = l.target else {
                continue;
            };
            if l.not_here {
                continue;
            }
            match l.item.value {
                0 => settings.set_option(o.id, false),
                1 => settings.set_option(o.id, true),
                n => {
                    let c = o.choices.get(usize::from(n) - 2).map(|(id, _)| *id);
                    settings.set_choice(o.id, c);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::system::GpuVendor;

    fn hw() -> Hardware {
        Hardware {
            gpu_vendor: GpuVendor::Amd,
            gpu_family: GpuFamily::Rdna2,
            ..Default::default()
        }
    }

    #[test]
    fn the_table_is_complete_unique_and_leaves_personal_keys_out() {
        let mut seen = std::collections::BTreeSet::new();
        for k in TABLE {
            assert!(seen.insert(*k), "{k} twice");
            assert!(default_value(k).is_some(), "{k} is not in this build");
            for bad in [
                "resolution",
                "hdr",
                "hdr_paper_white",
                "hdr_peak_nits",
                "frame_rate",
                "language",
                "game_dir",
                "game_exe",
            ] {
                assert!(*k != format!("g:{bad}") && *k != format!("o:{bad}"), "{k}");
            }
            assert!(!k.contains("path") && !k.contains("folder"), "{k}");
        }
        // Every shareable key and option is in the table: a new one must be
        // appended to it.
        for s in graphics::SETTINGS {
            if s.group != graphics::Group::Display {
                assert!(
                    TABLE.contains(&format!("g:{}", s.key).as_str()),
                    "{}",
                    s.key
                );
            }
        }
        for s in graphics::NATIVE_SETTINGS {
            let key = format!("n:{}", s.key);
            assert_eq!(
                TABLE.contains(&key.as_str()),
                s.group != graphics::Group::Display,
                "{key}"
            );
        }
        for o in options::OPTIONS {
            assert!(TABLE.contains(&format!("o:{}", o.id).as_str()), "{}", o.id);
        }
        // Every profile field but those of the PC itself.
        for f in profile::FIELDS {
            let key = format!("p:{}", f.var);
            assert_eq!(
                TABLE.contains(&key.as_str()),
                !PROFILE_LEFT_OUT.contains(&f.var),
                "{key}"
            );
        }
        assert!(TABLE.len() < 0x4000);
    }

    #[test]
    fn a_fresh_config_has_nothing_to_share() {
        let code = encode(&Settings::default(), &IniDoc::default(), &hw());
        let p = decode(&code).unwrap();
        assert!(p.items.is_empty());
        assert_eq!(p.version, own_version());
        assert_eq!(p.family, family_code(GpuFamily::Rdna2));
    }

    #[test]
    fn a_code_round_trips() {
        let mut s = Settings::default();
        s.set_option("anisotropy16", true);
        s.set_option("job_ring", true);
        s.set_option("thread_layout", true);
        s.set_choice("xefg_resume", Some("4"));
        s.console = Console::SeriesX;
        let mut doc = IniDoc::default();
        doc.set("picture", "upscaler", "fsr");
        doc.set("untested", "vrs_enabled", "off");
        doc.set("picture", "resolution", "1280x720");
        let code = encode(&s, &doc, &hw());
        assert!(code.starts_with(PREFIX));
        let parsed = decode(&code).unwrap();
        // Forgiving of case, spaces and dashes.
        let sloppy = code.to_lowercase().replace('-', " ");
        assert_eq!(decode(&sloppy).unwrap(), parsed);
        // Nothing personal is in it.
        assert!(
            parsed
                .items
                .iter()
                .all(|i| !TABLE[i.key].contains("resolution"))
        );
        // A fresh PC reads it back to the same settings.
        let fresh = Settings::default();
        let fresh_doc = IniDoc::default();
        let pv = preview(&parsed, &fresh, &fresh_doc, &hw());
        assert!(!pv.other_card);
        let mut got = fresh.clone();
        pv.apply_options(&mut got);
        assert!(got.is_on("anisotropy16") && got.is_on("job_ring") && got.is_on("thread_layout"));
        assert_eq!(got.choice_of("xefg_resume"), Some("4"));
        assert_eq!(pv.console(), Some(Console::SeriesX));
        let ini = pv.ini_changes();
        assert!(ini.contains(&("picture", "upscaler", "fsr")), "{ini:?}");
        assert!(ini.contains(&("untested", "vrs_enabled", "off")));
        assert!(!ini.iter().any(|c| c.1 == "resolution"));
        // The flags: shaders prepared again, a shortcut, the picture.
        assert!(pv.any_shaders());
        let line = |id: &str| {
            pv.lines
                .iter()
                .find(|l| matches!(l.target, Target::Option(o) if o.id == id))
                .unwrap()
        };
        assert!(!line("job_ring").shaders && line("job_ring").risky);
        assert!(line("thread_layout").shaders && !line("thread_layout").risky);
        let up = pv
            .lines
            .iter()
            .find(|l| matches!(l.target, Target::Setting(s) if s.key == "upscaler"))
            .unwrap();
        assert!(up.picture);
        // Applying it to settings that already match changes nothing.
        let again = preview(&parsed, &got, &fresh_doc, &hw());
        assert!(
            again
                .lines
                .iter()
                .all(|l| matches!(l.target, Target::Setting(_) | Target::Console))
        );
    }

    #[test]
    fn the_programs_rows_and_the_titles_keys_are_shared() {
        let s = Settings::default();
        let mut doc = IniDoc::default();
        doc.set("picture", "draw_distance", "70%");
        doc.set("picture", "lens_flare", "off");
        doc.set("picture", "upscaler", "xess");
        doc.set("untested", "vrs_enabled", "off");
        // `default` is the program's own value: nothing to share for it.
        doc.set("picture", "frame_generation", "default");
        let code = encode(&s, &doc, &hw());
        let keys: Vec<&str> = decode(&code)
            .unwrap()
            .items
            .iter()
            .map(|i| TABLE[i.key])
            .collect();
        assert_eq!(
            keys,
            [
                "g:vrs_enabled",
                "n:upscaler",
                "n:lens_flare",
                "n:draw_distance"
            ]
        );
        let pv = preview(&decode(&code).unwrap(), &s, &IniDoc::default(), &hw());
        let ini = pv.ini_changes();
        for c in [
            ("picture", "draw_distance", "70%"),
            ("picture", "lens_flare", "off"),
            ("picture", "upscaler", "xess"),
            ("untested", "vrs_enabled", "off"),
        ] {
            assert!(ini.contains(&c), "{c:?} in {ini:?}");
        }
    }

    #[test]
    fn my_profile_rides_along_but_not_the_pcs_own_fields() {
        let mut s = Settings {
            profile_on: true,
            ..Default::default()
        };
        for (k, v) in [
            ("HUSTLER_UPSCALER_SCALE", "balanced"),
            ("HUSTLER_DRAW_DISTANCE", "73%"),
            ("HUSTLER_CROWD_DENSITY", "150%"),
            ("HUSTLER_FRAME_GENERATION", "2x"),
            ("HUSTLER_FRAME_GENERATOR", "xess"),
            ("HUSTLER_NO_VIGNETTE", "1"),
            ("HUSTLER_RESOLUTION", "2560x1440"),
            ("HUSTLER_FRAME_RATE", "30"),
            ("HUSTLER_SDL_PATH", "C:\\sdl"),
        ] {
            profile::set(&mut s.profile, k, Some(v));
        }
        let code = encode(&s, &IniDoc::default(), &hw());
        let parsed = decode(&code).unwrap();
        let fresh = Settings::default();
        let pv = preview(&parsed, &fresh, &IniDoc::default(), &hw());
        let mut got = fresh.clone();
        pv.apply_profile(&mut got);
        assert!(got.profile_on);
        let get = |k: &str| got.profile.get(k).map(String::as_str);
        assert_eq!(get("HUSTLER_UPSCALER_SCALE"), Some("balanced"));
        assert_eq!(get("HUSTLER_DRAW_DISTANCE"), Some("73%"));
        assert_eq!(get("HUSTLER_CROWD_DENSITY"), Some("150%"));
        assert_eq!(get("HUSTLER_FRAME_GENERATOR"), Some("xess"));
        assert_eq!(get("HUSTLER_NO_VIGNETTE"), Some("1"));
        for k in PROFILE_LEFT_OUT {
            assert_eq!(get(k), None, "{k} stays on its PC");
        }
        let line = |var: &str| {
            pv.lines
                .iter()
                .find(|l| matches!(l.target, Target::Profile(f) if f.var == var))
                .unwrap()
        };
        assert!(
            line("HUSTLER_FRAME_GENERATION").risky,
            "frame generation relaxes G3"
        );
        assert!(!line("HUSTLER_NO_VIGNETTE").shaders && line("HUSTLER_NO_VIGNETTE").picture);
        assert!(!pv.any_shaders(), "the profile prepares nothing again");
        // A code that clears a field: from mine to the preset's.
        let back = preview(
            &decode(&encode(&fresh, &IniDoc::default(), &hw())).unwrap(),
            &got,
            &IniDoc::default(),
            &hw(),
        );
        assert!(
            back.lines.is_empty(),
            "a fresh config carries nothing, so nothing changes"
        );
        // Out of range is refused.
        let at = TABLE
            .iter()
            .position(|k| *k == "p:HUSTLER_DRAW_DISTANCE")
            .unwrap();
        let v = own_version();
        assert_eq!(
            decode(&pack(
                v,
                0,
                &[Item {
                    key: at,
                    value: 200
                }]
            )),
            Err(ShareError::BadValue)
        );
        let use_at = TABLE.iter().position(|k| *k == "p:use").unwrap();
        assert_eq!(
            decode(&pack(
                v,
                0,
                &[Item {
                    key: use_at,
                    value: 2
                }]
            )),
            Err(ShareError::BadValue)
        );
    }

    #[test]
    fn a_code_for_another_card_says_so() {
        let mut s = Settings::default();
        s.set_option("anisotropy16", true);
        let code = encode(&s, &IniDoc::default(), &hw());
        let nv = Hardware {
            gpu_vendor: GpuVendor::Nvidia,
            gpu_family: GpuFamily::Rtx40,
            ..Default::default()
        };
        let pv = preview(
            &decode(&code).unwrap(),
            &Settings::default(),
            &IniDoc::default(),
            &nv,
        );
        assert!(pv.other_card);
    }

    #[test]
    fn a_wrong_code_is_rejected() {
        let mut s = Settings::default();
        s.set_option("anisotropy16", true);
        let code = encode(&s, &IniDoc::default(), &hw());
        // A changed letter: the check bytes fail.
        let mut bad: Vec<char> = code.chars().collect();
        let at = bad.len() - 3;
        bad[at] = if bad[at] == '2' { '3' } else { '2' };
        let bad: String = bad.into_iter().collect();
        assert!(matches!(
            decode(&bad),
            Err(ShareError::Checksum | ShareError::NotACode)
        ));
        assert_eq!(decode("hello"), Err(ShareError::NotACode));
        assert_eq!(decode("SC1-"), Err(ShareError::Short));
        assert_eq!(decode(&"A".repeat(MAX_INPUT + 1)), Err(ShareError::TooLong));
        // A letter that is not base32.
        assert_eq!(decode("SC1-UUUUU"), Err(ShareError::NotACode));
    }

    #[test]
    fn unknown_keys_values_and_duplicates_are_rejected_even_with_a_good_checksum() {
        let v = own_version();
        let ok = Item { key: 1, value: 0 };
        assert!(decode(&pack(v, 0, &[ok])).is_ok());
        // A key past the table.
        let unknown = Item {
            key: TABLE.len(),
            value: 1,
        };
        assert_eq!(decode(&pack(v, 0, &[unknown])), Err(ShareError::UnknownKey));
        // A value past the setting's list.
        let o = TABLE.iter().position(|k| *k == "o:anisotropy16").unwrap();
        let big = Item { key: o, value: 9 };
        assert_eq!(decode(&pack(v, 0, &[big])), Err(ShareError::BadValue));
        // The same key twice.
        let on = Item { key: o, value: 1 };
        assert_eq!(decode(&pack(v, 0, &[on, on])), Err(ShareError::Malformed));
        // Too many items.
        let many: Vec<Item> = (0..=MAX_ITEMS).map(|_| on).collect();
        assert_eq!(decode(&pack(v, 0, &many)), Err(ShareError::Malformed));
        // An older or a newer format.
        for format in [FORMAT - 1, FORMAT + 1] {
            let mut b = vec![format, 0, 0, 0, 0, 0];
            let c = check_bytes(&b);
            b.extend(c);
            let text = format!("SC1{}", base32(&b));
            assert_eq!(decode(&text), Err(ShareError::Format));
        }
    }

    #[test]
    fn base32_and_varints_round_trip() {
        for len in 0..12 {
            let bytes: Vec<u8> = (0..len).map(|i| (i * 37 + 5) as u8).collect();
            assert_eq!(unbase32(&base32(&bytes)).unwrap(), bytes, "{len}");
        }
        for v in [0usize, 1, 127, 128, 300, 16383] {
            let mut b = Vec::new();
            put_varint(&mut b, v);
            let mut at = 0;
            assert_eq!(get_varint(&b, &mut at), Some(v));
            assert_eq!(at, b.len());
        }
    }
}
