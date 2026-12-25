//! Rows of the menu's own file that a part of this program reads when it begins, from the variable that is its switch: the menu's file says it unless
//! somebody has said it outside. They count from the next start on.
use std::path::Path;

/// The rows, the variables, and what the variable gets for a value of the row where that is another text.
const ROWS: &[(&str, &str, &[(&str, &str)])] = &[
    ("hdr_paper_white", "HUSTLER_HDR_PAPER_WHITE", &[]),
    ("hdr_max_nits", "HUSTLER_HDR_MAX_NITS", &[]),
    ("perf_overlay", "HUSTLER_PERF_OVERLAY", &[]),
    ("cutscene_bars", "HUSTLER_CUTSCENE_BARS", &[]),
    ("aniso", "HUSTLER_ANISO", &[]),
    ("tearing", "HUSTLER_NO_TEARING", &[("0", "1"), ("1", "0")]),
    ("achievements", "HUSTLER_ACHIEVEMENTS", &[]),
    ("pause_entries", "HUSTLER_PAUSE_ENTRIES", &[]),
    ("record_guard", "HUSTLER_RECORD_GUARD", &[]),
    ("recording_threads", "HUSTLER_SUBRENDER_WORKERS", &[("title", "5")]),
    ("stream_budget", "HUSTLER_STREAM_BUDGET_MB", &[]),
    ("prompts", "HUSTLER_PROMPTS", &[]),
    ("dualsense", "HUSTLER_DUALSENSE", &[]),
    ("ds_triggers", "HUSTLER_DS_TRIGGERS", &[]),
    ("ds_trigger_strength", "HUSTLER_DS_TRIGGER_STRENGTH", &[]),
    ("ds_trigger_strength_left", "HUSTLER_DS_TRIGGER_STRENGTH_LEFT", &[]),
    ("ds_trigger_strength_right", "HUSTLER_DS_TRIGGER_STRENGTH_RIGHT", &[]),
    ("ds_lightbar", "HUSTLER_DS_LIGHTBAR", &[]),
    ("ds_haptics", "HUSTLER_DS_HAPTICS", &[]),
    ("haptics_gain", "HUSTLER_HAPTICS_GAIN_DB", &[]),
    ("map_key_speed", "HUSTLER_KEY_STICK_MENU", &[]),
    ("rebar", "HUSTLER_GPU_UPLOAD", &[]),
    ("rr_raw", "LARP_RR_RAW", &[]),
    ("allow_taa_off", "LARP_ALLOW_TAA_OFF", &[]),
    ("mip_bias_floor", "LARP_MIP_BIAS_FLOOR", &[]),
    ("tree_fix", "LARP_TREE_FIX", &[]),
    ("sampler_point_mip_aniso", "LARP_SAMPLER_POINT_MIP_ANISO", &[]),
    ("window_fence", "LARP_WINDOW_FENCE", &[]),
    ("rt_ultra", "LARP_RT_ULTRA", &[]),
    ("rt_experimental", "LARP_RT_EXPERIMENTAL", &[]),
    ("reflection_tiles", "LARP_REFLECTION_TILES", &[]),
    ("ultra_reflection_upscale", "LARP_ULTRA_REFLECTION_UPSCALE", &[]),
    ("ultra_probe_atlas", "LARP_ULTRA_PROBE_ATLAS", &[]),
    ("rr_water", "LARP_RR_WATER", &[]),
    ("rr_specular_motion", "LARP_RR_SPECULAR_MOTION", &[]),
    ("rr_sanitize_color", "LARP_RR_SANITIZE_COLOR", &[]),
    ("dlss_mask_combine", "LARP_DLSS_MASK_COMBINE", &[]),
    ("dlss_jitter_floor", "LARP_DLSS_JITTER_FLOOR", &[]),
    ("dlss_keep_sr", "LARP_DLSS_KEEP_SR", &[]),
    ("monitor", "LARP_MONITOR", &[]),
    ("window_place", "LARP_WINDOW_PLACE", &[]),
    ("hdr_refresh", "LARP_HDR_REFRESH", &[]),
    ("reshade", "LARP_RESHADE", &[]),
    ("rain_sky", "LARP_WEATHER_RAIN_SKY", &[]),
    ("rain_linear", "LARP_WEATHER_RAIN_LINEAR", &[]),
    ("exit_game", "LARP_EXIT_GAME", &[]),
    ("gpu_awake_light", "LARP_GPU_AWAKE_LIGHT", &[]),
    ("audio_mmcss", "LARP_AUDIO_MMCSS", &[]),
    ("menu_keys", "LARP_MENU_KEYS", &[]),
    ("overlay_key", "LARP_OVERLAY_KEY", &[]),
    ("frame_warp_own", "LARP_FRAME_WARP_OWN", &[]),
    ("fg_reset_guard", "LARP_FG_RESET_GUARD", &[]),
    ("frame_waitable_timer", "LARP_FRAME_WAITABLE_TIMER", &[]),
    ("mouse_reclaim", "LARP_MOUSE_RECLAIM", &[]),
    ("ime_detach", "LARP_IME_DETACH", &[]),
    ("pad_taps", "LARP_PAD_TAPS", &[]),
    ("kept_mib", "LARP_PC_RENDER_KEPT_MIB", &[]),
    ("kept_seconds", "LARP_PC_RENDER_KEPT_SECONDS", &[]),
    ("stream_speed_rule", "LARP_STREAM_SPEED_RULE", &[]),
    ("hair_shadow_fix", "LARP_HAIR_SHADOW_FIX", &[]),
    ("d16_bias", "LARP_D16_BIAS", &[]),
    ("frame_batch_guard", "LARP_FRAME_BATCH_GUARD", &[]),
    ("node_lock_pair", "LARP_NODE_LOCK_PAIR", &[]),
    ("node_wait_s", "LARP_NODE_WAIT_S", &[]),
    ("stall_s", "LARP_STALL_S", &[]),
    ("stall_removed_check", "LARP_STALL_REMOVED_CHECK", &[]),
    ("pool_full_guard", "LARP_POOL_FULL_GUARD", &[]),
    ("entry_type_guard", "LARP_ENTRY_TYPE_GUARD", &[]),
    ("scene_queue_room", "LARP_SCENE_QUEUE_ROOM", &[]),
    ("title_watchdog", "LARP_TITLE_WATCHDOG", &[]),
    ("title_guards", "LARP_TITLE_GUARDS", &[]),
    ("view_finish_guard", "LARP_VIEW_FINISH_GUARD", &[]),
    ("water_full_record", "LARP_WATER_FULL_RECORD", &[]),
    ("jobpool_log", "LARP_JOBPOOL_LOG", &[]),
    ("jobpool_scale", "LARP_JOBPOOL_SCALE", &[]),
    ("load_hand_over", "LARP_LOAD_HAND_OVER", &[]),
    ("load_poll_us", "LARP_LOAD_POLL_US", &[]),
    ("audio_pacer_hires", "LARP_AUDIO_PACER_HIRES", &[]),
    ("dstorage_memprio", "LARP_DSTORAGE_MEMPRIO", &[]),
    ("dstorage_shield", "LARP_DSTORAGE_SHIELD", &[]),
    ("d3d12_bg_mode", "LARP_D3D12_BG_MODE", &[]),
    ("driver_cache_trim", "LARP_DRIVER_CACHE_TRIM", &[]),
    ("frame_times", "LARP_FRAME_TIMES", &[]),
    ("rain_linear_exp", "LARP_WEATHER_RAIN_LINEAR_EXP", &[]),
    ("ray_regen_split", "LARP_FSR_RAY_REGEN_SPLIT", &[]),
    ("ray_regen_stability", "LARP_FSR_RAY_REGEN_STABILITY", &[]),
    ("ray_regen_max_radiance", "LARP_FSR_RAY_REGEN_MAX_RADIANCE", &[]),
    ("ray_regen_diffuse_hit", "LARP_FSR_RAY_REGEN_DIFFUSE_HIT", &[]),
    ("ray_regen_bypass", "LARP_FSR_RAY_REGEN_BYPASS", &[]),
    ("ray_regen_validation", "LARP_FSR_RAY_REGEN_VALIDATION", &[]),
];

/// What the row "Controls" asks of the parts that read pads and keys.
const CONTROLS: &[(&str, &[(&str, &str)])] =
    &[("mnk", &[("HUSTLER_MNK", "1"), ("HUSTLER_NO_PADS", "1")]), ("pad", &[("HUSTLER_MNK", "0")]), ("dualsense", &[("HUSTLER_MNK", "0"), ("HUSTLER_DUALSENSE", "1"), ("HUSTLER_PROMPTS", "playstation")])];

pub(crate) fn has(row: &str) -> bool {
    row == "controls" || ROWS.iter().any(|r| r.0 == row)
}

/// What the row's variable gets.
fn said(row: usize, value: &str) -> String {
    let (.., texts) = ROWS[row];
    texts.iter().find(|(of, _)| *of == value).map_or(value, |(_, text)| text).to_owned()
}

/// Sets a variable that nobody has set outside.
fn give(variable: &'static str, value: &str, why: &str) {
    if std::env::var_os(variable).is_some_and(|v| !v.is_empty()) && !super::super::by_menu(variable) {
        return;
    }
    tracing::info!("menu: {why}: {variable}={value}");
    // SAFETY: Windows has a lock of its own for these.
    unsafe { std::env::set_var(variable, value) };
    super::super::set_by_menu(variable);
}

/// Rows whose part begins before the menu's file is read with the others (`crate::start`): the player's ReShade before any card is
/// asked for, the window's kept place before the settings.
const EARLY: [&str; 2] = ["reshade", "window_place"];

/// What row `i` gives its variable for `value`: `frame_times` on names `frame_times.txt` beside `settings` (the switch takes a file).
fn given(i: usize, value: &str, settings: &Path) -> String {
    match ROWS[i].0 {
        "frame_times" if value == "1" => settings.with_file_name("frame_times.txt").display().to_string(),
        _ => said(i, value),
    }
}

/// The rows of [`EARLY`] as the menu's file has them, before their parts begin.
pub(crate) fn early(settings: &Path) {
    let kept = super::super::menu_values(settings);
    for (i, &(row, variable, _)) in ROWS.iter().enumerate().filter(|(_, r)| EARLY.contains(&r.0)) {
        if let Some(value) = kept.get(row) {
            give(variable, &given(i, value, settings), &format!("{row} is kept"));
        }
    }
}

/// Before those parts begin: the rows as the menu's file has them.
pub(crate) fn rows(settings: &Path) {
    let kept = super::super::menu_values(settings);
    for (i, &(row, variable, _)) in ROWS.iter().enumerate() {
        if let Some(value) = kept.get(row) {
            give(variable, &given(i, value, settings), &format!("{row} is kept"));
        }
    }
    let controls = kept.get("controls").and_then(|value| CONTROLS.iter().find(|(of, _)| of == value));
    for (variable, value) in controls.map_or(&[][..], |(_, all)| all) {
        give(variable, value, "controls is kept");
    }
    // (Without pads they stay on, or nothing would be left to play with.)
    if controls.is_none_or(|(of, _)| *of != "mnk") && csr_input::kept_in_controls_ini("enabled").is_some_and(|on| matches!(on.trim(), "0" | "off" | "false")) {
        give("HUSTLER_MNK", "0", "mouse and keyboard are off");
    }
    super::at_once::begins(&kept);
    super::engine::choose(kept.get("engine").map_or("native", String::as_str));
    crate::render::generate::rest_in_cutscenes(kept.get("cutscene_gate").is_some_and(|v| v == "1"));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_are_there_and_say_what_the_parts_read() {
        assert!(super::super::super::extra::start("controls").is_some());
        for (row, ..) in ROWS {
            assert!(super::super::super::extra::start(row).is_some(), "{row}");
        }
        let of = |row: &str, value| said(ROWS.iter().position(|r| r.0 == row).unwrap(), value);
        assert_eq!((of("tearing", "0"), of("recording_threads", "title"), of("stream_budget", "3000")), ("1".into(), "5".into(), "3000".into()));
        // The frame times row names a file beside the settings; the others give their value as it is.
        let at = |row: &str| ROWS.iter().position(|r| r.0 == row).unwrap();
        let settings = Path::new(r"C:\csr\settings.ini");
        assert_eq!(given(at("frame_times"), "1", settings), r"C:\csr\frame_times.txt");
        assert_eq!(given(at("tree_fix"), "0", settings), "0");
        assert!(EARLY.iter().all(|row| ROWS.iter().any(|r| r.0 == *row)));
    }

    /// Every row of a ported switch (`LARP_*`): its first value is empty (the variable stays unset, the switch's own default), and the
    /// variable is the one its start option names.
    #[test]
    fn the_ported_switches_rows_leave_their_default_to_the_switch() {
        use super::super::super::extra::{STARTS, start};
        for &(row, variable, _) in ROWS.iter().filter(|r| r.1.starts_with("LARP_") && r.0 != "rr_raw") {
            let o = &STARTS[start(row).unwrap()];
            assert_eq!(o.values[0].0, "", "{row}");
            assert_eq!(o.first, Some(variable), "{row}");
            assert!(o.values[1..].iter().all(|(v, _)| !v.is_empty()), "{row}");
        }
    }

    /// The early rows reach their switch from the menu's file before the menu is read: a kept `reshade = 1` is `LARP_RESHADE=1`, a
    /// row left at its default (no line) sets nothing.
    #[test]
    fn the_early_rows_hand_their_switch_over() {
        let folder = std::env::temp_dir().join(format!("csr-begin-early-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("menu_style.ini"), "reshade = 1\n").unwrap();
        // SAFETY: a test's own variables, read by nothing else of the tests.
        unsafe {
            std::env::remove_var("LARP_RESHADE");
            std::env::remove_var("LARP_WINDOW_PLACE");
        }
        early(&folder.join("settings.ini"));
        assert_eq!(std::env::var("LARP_RESHADE").as_deref(), Ok("1"));
        assert!(std::env::var_os("LARP_WINDOW_PLACE").is_none());
        // SAFETY: as above.
        unsafe { std::env::remove_var("LARP_RESHADE") };
        let _ = std::fs::remove_dir_all(&folder);
    }

    /// Every row is in both looks' layouts once: csr's (F10's classic panel and the new look in csr's) and the engine's.
    #[test]
    fn every_row_is_in_both_layouts() {
        let csr: Vec<&str> = crate::panels::csr::layout::LAYOUT.iter().flat_map(|(_, sections)| sections.iter()).flat_map(|(_, keys)| keys.iter().copied()).collect();
        let engine = super::super::super::look::layout_keys();
        for (row, ..) in ROWS {
            let key = format!("+{row}");
            assert_eq!(csr.iter().filter(|k| **k == key).count(), 1, "{row} in csr's layout");
            assert_eq!(engine.iter().filter(|k| **k == key).count(), 1, "{row} in the engine's layout");
        }
    }
}
