//! The settings menu's tabs and sections in csr's order (the larp F10 menu's `LAYOUT`), with
//! every row the engine's menu has (`super::super::f1` look's `LAYOUT`) in the csr tab it fits:
//! csr's tabs first (Display, Controls, HUD, Achievements, Memory, Upscaling, Frames,
//! Performance), then the engine's own (Lighting, Shadows, Tools, Advanced). A key no row
//! answers on this engine is passed over, as the engine's menu does. The menu's actions are rows
//! of Display > Menu (`*export`, `*import_save`...), as in the larp menu, and on the bar too.
//! Not here: the engine's QUICK tab (its cards are rows of their own tabs), the parts of the
//! engine's own stats panel (`+stats_*`: csr's F9 has its own rows).

/// The tested options' places: tab, then its sections and their keys.
pub(crate) const LAYOUT: &[(&str, &[(&str, &[&str])])] = &[
    (
        "look.tab.display",
        &[
            (
                "look.section.output",
                &[
                    "*console",
                    "+display_mode",
                    "resolution",
                    "frame_rate",
                    "background_fps",
                    "sync_interval",
                    "+tearing",
                    "+pace",
                    "+aspect_ratio",
                    "+supersampling",
                    "+stretch",
                    "+pause_bars",
                    "+cutscene_bars",
                    "+adapter",
                    "+monitor",
                    "+window_place",
                ],
            ),
            ("look.section.image", &["gamma", "exposure", "letterbox"]),
            ("look.section.hdr", &["hdr", "+hdr", "hdr_paper_white", "+hdr_paper_white", "hdr_peak_nits", "+hdr_max_nits", "hdr_black_level", "hdr_brightness", "+hdr_refresh"]),
            (
                "look.section.effects",
                &[
                    "vignette",
                    "+vignette",
                    "+aim_vignette",
                    "film_grain",
                    "lens_flares",
                    "+lens_flare",
                    "+darkening_strength",
                    "+screen_gradient",
                    "+screen_overlay",
                    "+depth_of_field",
                    "+heat_haze",
                    "tc_chromatic_aberration",
                    "+weather",
                    "+reshade",
                ],
            ),
            ("look.section.fov", &["fov_third_on_foot", "fov_third_vehicle", "fov_first_on_foot", "fov_first_vehicle"]),
            ("look.section.language", &["language"]),
            ("look.section.weather", &["weather_fix", "+rain_sky", "+rain_linear"]),
            ("look.section.photos", &["+photo_export", "+photo_location", "+screenshot_folder"]),
            ("look.section.start", &["+skip_intro", "+skip_start", "+dark_title", "+exit_game"]),
            ("look.section.power", &["+keep_awake", "+pause_idle", "+record_side", "+gpu_awake_light"]),
            ("look.section.sound", &["+dsp_gain", "+audio_mmcss"]),
            ("look.section.support", &["+bug_bundle", "*zip_logs"]),
            (
                "look.section.menu",
                &[
                    "*style",
                    "*see",
                    "*text",
                    "+menu_layout",
                    "+menu_graphs",
                    "+menu_keys",
                    "*export",
                    "*import",
                    "*export_save",
                    "*import_save",
                    "*auto",
                    "*fair",
                    "*bench_s",
                    "*bench_x",
                    "*preload",
                    "*clear_shaders",
                    "*restart",
                    "*reset_all",
                ],
            ),
        ],
    ),
    (
        "look.tab.controls",
        &[
            ("look.section.share_controls", &[]),
            ("look.section.input", &["+controls", "*mnk", "+game_keyboard", "+mouse_capture", "+english_keyboard", "+mouse_reclaim", "+ime_detach"]),
            (
                "look.section.mouse",
                &[
                    "+sensitivity",
                    "+ads_sensitivity",
                    "+native_mouse",
                    "+invert_y",
                    "+lmb_melee",
                    "+menu_mouse",
                    "+wheel_invert",
                    "+mouse_linear_look",
                    "+wheel_sensitivity",
                    "+wheel_radial_panels",
                    "+stick_drag_range",
                    "+map_drag_invert",
                    "+map_wheel_invert",
                    "+map_drag_sensitivity",
                    "+map_key_speed",
                ],
            ),
            ("look.section.camera", &["first_person", "+vehicle_auto_center"]),
            ("look.section.vehicle", &["*keyboard_driving", "+smooth_steering", "+gas_ramp", "+flight_mouse", "+wheel_hold"]),
            ("look.section.binding_options", &["+bindings_only"]),
            (
                "look.section.pad",
                &[
                    "+prompts",
                    "+dualsense",
                    "+ds_triggers",
                    "+ds_trigger_strength",
                    "+ds_trigger_strength_left",
                    "+ds_trigger_strength_right",
                    "+ds_lightbar",
                    "+ds_haptics",
                    "+haptics_gain",
                    "+generic_pads",
                    "*pad_map",
                    "+hid_pads",
                    "+pad_taps",
                ],
            ),
            ("look.section.pad_speaker", &["ds_speaker", "ds_speaker_gain", "ds_police_radio"]),
            ("look.section.sticks", &["left_stick_sensitivity", "left_stick_curve", "right_stick_sensitivity", "right_stick_curve", "stick_dead_zone"]),
            (
                "look.section.vibration",
                &[
                    "+vibration_strength",
                    "+trigger_vibration_strength",
                    "+vibration_game",
                ],
            ),
            ("look.section.pad_bindings", &[]),
            ("look.section.key_strength", &["+lt_strength", "+rt_strength", "+strength_step"]),
            ("look.section.bindings", &[]),
        ],
    ),
    (
        "look.tab.hud",
        &[
            ("look.section.indicators", &["+advisor", "+what_limits_fps", "+fps_line"]),
            ("look.section.alerts", &["perf_alerts", "alert_frames", "alert_vram", "alert_shaders", "alert_hitches", "alert_integrity", "alert_runtime"]),
            (
                "look.section.panels",
                &[
                    "+panel_shown",
                    "+perf_overlay",
                    "+overlay_key",
                    "+panel_corner",
                    "+panel_scale",
                    "+panel_opacity",
                    "+panel_color",
                ],
            ),
            ("look.section.panel_small", &["+panel_small_detail"]),
            ("look.section.hud", &["hud_placement", "hud_scale"]),
        ],
    ),
    ("look.tab.achievements", &[("look.section.achievements", &["*awards", "achievements", "+achievements", "achievement_toasts", "+pause_entries"])]),
    (
        "look.tab.memory",
        &[
            ("look.section.memory", &["+stream_budget", "+card_budget", "*heap", "+rebar", "+rrb", "nvapi_cvv"]),
            ("look.section.copies", &["+wc_no_back", "+inplace_view", "+soft_views", "+texture_no_wait"]),
            ("look.section.texture_memory", &["texture_detail", "+texture_pass_budget", "+kept_mib", "+kept_seconds", "+stream_speed_rule"]),
            ("look.section.ram", &["+ram_trim", "+pipeline_release", "+audio_heap_lock"]),
        ],
    ),
    (
        "look.tab.upscaling",
        &[
            ("look.section.presets", &["+picture_preset", "+graphics_preset", "+preset"]),
            (
                "look.section.upscaler",
                &[
                    "upscaler",
                    "scaling_mode",
                    "upscaler_mode",
                    "upscaler_sharpening",
                    "+dlss_preset",
                    "+dlss_jitter_floor",
                    "+dlss_keep_sr",
                    "+sharpener",
                    "ray_reconstruction",
                    "+ray_reconstruction",
                    "rr_preset",
                    "+rr_preset",
                    "+rr_raw",
                    "+rr_water",
                    "+rr_specular_motion",
                    "+rr_sanitize_color",
                    "+dlss_mask_combine",
                    "neural_rendering",
                    "neural_rendering_scale",
                    "neural_rendering_intensity",
                    "neural_rendering_structure",
                    "neural_rendering_tone",
                    "neural_rendering_skin",
                    "neural_rendering_auto_mask",
                    "fsr_ray_regen",
                    "gi_disocclusion_fix",
                    "optiscaler",
                ],
            ),
            (
                "look.section.detail",
                &[
                    "taa",
                    "+allow_taa_off",
                    "texture_bias",
                    "+mip_bias",
                    "+mip_bias_floor",
                    "+aniso",
                    "draw_distance",
                    "+cull_area",
                    "tc_smooth_slod_fade",
                    "tc_crystal_water",
                    "+tree_fix",
                    "+sampler_point_mip_aniso",
                    "+window_fence",
                ],
            ),
            (
                "look.section.ray_tracing",
                &[
                    "+ray_tracing",
                    "reflection_quality",
                    "+hw_rt_host",
                    "+hw_rt_positions",
                    "+hw_rt_compact",
                    "tc_rt_reflection_roughness",
                    "tc_gi_probe_bounce",
                    "tc_rt_bvh_distance",
                    "+rt_ultra",
                    "+rt_experimental",
                    "+reflection_tiles",
                    "+ultra_reflection_upscale",
                    "+ultra_probe_atlas",
                ],
            ),
        ],
    ),
    (
        "look.tab.frames",
        &[
            (
                "look.section.generation",
                &[
                    "frame_generation",
                    "frame_generator",
                    "+fg_backend",
                    "xell_tick",
                    "frame_warp",
                    "frame_warp_reach",
                    "frame_warp_stick_rate",
                    "frame_warp_mouse_calibration",
                    "frame_warp_timing",
                    "+frame_warp_own",
                    "fsr_fg_swapchain",
                    "+fsr4_int8",
                    "+cutscene_gate",
                    "+movie_gate",
                    "+fg_reset_guard",
                ],
            ),
            ("look.section.latency", &["reflex", "antilag2", "+frame_waitable_timer"]),
            ("look.section.blur", &["motion_blur", "motion_blur_limit", "motion_blur_scale"]),
        ],
    ),
    (
        "look.tab.performance",
        &[
            ("look.section.world_draws", &["draw_scale", "crowd_density", "traffic_density"]),
        ],
    ),
    (
        "look.tab.lighting",
        &[(
            "look.section.image",
            &[
                "+light_estimate",
                "+shadow_lift",
                "+neutral_probe",
                "+reflection_estimate",
                "+fog_cap",
                "+water_light",
                "+leave_out",
                "+repainted_textures",
                "+chroma_scrub",
                "+mirror_light",
                "+hair_shadow_fix",
                "+d16_bias",
            ],
        )],
    ),
    ("look.tab.shadows", &[("look.section.rt_shadows", &["+distant_rt_shadows"])]),
    (
        "look.tab.tools",
        &[("look.section.folders", &["*home_folder", "*cache_folder"]), ("look.section.shaders", &["+preload_workers", "+engine"])],
    ),
    (
        "look.tab.advanced",
        &[
            (
                "look.section.renderer",
                &[
                    "+early_depth",
                    "+relay",
                    "+card_steps",
                    "+placed_fills",
                    "+narrow_barriers",
                    "+indirect_batch",
                    "+card_buffers_min_kb",
                    "+port_constants",
                    "+thin",
                    "+join_parts",
                    "+async_submit",
                    "+recording_threads",
                    "+bake_flush_narrow",
                ],
            ),
            (
                "look.section.title_fixes",
                &[
                    "+rain_range",
                    "+record_guard",
                    "+skip_title_asserts",
                    "+frame_batch_guard",
                    "+node_lock_pair",
                    "+node_wait_s",
                    "+stall_s",
                    "+stall_removed_check",
                    "+pool_full_guard",
                    "+entry_type_guard",
                    "+scene_queue_room",
                    "+title_watchdog",
                    "+title_guards",
                    "+view_finish_guard",
                    "+water_full_record",
                ],
            ),
            (
                "look.section.diagnostics",
                &[
                    "+jobpool_log",
                    "+jobpool_scale",
                    "+load_hand_over",
                    "+load_poll_us",
                    "+audio_pacer_hires",
                    "+dstorage_memprio",
                    "+dstorage_shield",
                    "+d3d12_bg_mode",
                    "+driver_cache_trim",
                    "+frame_times",
                    "+rain_linear_exp",
                    "+ray_regen_split",
                    "+ray_regen_stability",
                    "+ray_regen_max_radiance",
                    "+ray_regen_diffuse_hit",
                    "+ray_regen_bypass",
                    "+ray_regen_validation",
                ],
            ),
        ],
    ),
];

/// Where the untested options go: csr's own tabs (Quality, Shadows, Textures, Water), as the
/// larp menu had them, the shadows' with the engine's ray-traced ones.
pub(crate) const UNTESTED_INTO: [&str; 4] = ["look.tab.quality", "look.tab.shadows", "look.tab.textures", "look.tab.water"];

/// The tab the engine's neural rendering tab follows.
pub(crate) const NEURAL_AFTER: &str = "look.tab.upscaling";

/// The tab the options this layout does not name go to, under "Other".
pub(crate) const OTHER_IN: &str = "look.tab.display";

#[cfg(test)]
mod tests {
    use super::LAYOUT;

    #[test]
    fn every_key_is_placed_once() {
        let mut seen = std::collections::HashSet::new();
        for (_, sections) in LAYOUT {
            for (_, keys) in *sections {
                for key in *keys {
                    assert!(seen.insert(*key), "{key} is placed twice");
                }
            }
        }
    }
}
