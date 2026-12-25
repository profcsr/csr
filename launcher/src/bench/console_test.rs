//! The console test run: a normal play session with one console's own
//! settings and a 60 fps cap, for this run only.
//!
//! The engine has no per-run override for a normal start, so the settings
//! file is backed up, the values are written, and the file is put back when
//! the game exits (and at the next launcher start, if a copy is left over).
//! The player's saved settings are never what stays.

use std::path::{Path, PathBuf};

use crate::config::graphics;
use crate::config::options::{self, Tier};
use crate::config::{Console, Settings};
use crate::engine::ini::{self, IniDoc};

/// The console's own settings: `(settings.ini key, Series S, Series X)`.
/// The 60 fps cap and a sync interval of 1 replace the console's 30 and 2.
const ROWS: &[(&str, &str, &str)] = &[
    ("resolution", "1920x1080", "3840x2160"),
    ("frame_rate", "60", "60"),
    ("motion_blur", "on", "on"),
    ("sync_interval", "1", "1"),
    ("desired_fps", "60", "60"),
    ("directional_shadow_quality", "medium", "high"),
    ("global_illumination_quality", "medium", "medium"),
    ("lighting_quality", "medium", "medium"),
    ("local_shadow_quality", "low", "high"),
    ("mirror_quality", "high", "high"),
    ("particle_quality", "medium", "medium"),
    ("reflection_quality", "low", "low"),
    ("subsurface_scatter_quality", "medium", "medium"),
    ("tessellation", "low", "high"),
    ("texture_quality", "medium", "high"),
    ("volumetrics_quality", "ultra", "ultra"),
    ("water_quality", "ultra", "ultra"),
    ("async_compute_enabled", "on", "on"),
    ("alpha_transmission", "high", "high"),
    ("bvh_quality", "low", "high"),
    ("damage_models_enabled", "on", "on"),
    ("decal_quality", "high", "high"),
    ("decoration_texture_shift", "1", "0"),
    ("deepsurface_quality", "high", "high"),
    ("directional_screen_space_shadow_quality", "0", "0"),
    ("fur_display_quality", "medium", "medium"),
    ("grass_lod", "0.8", "1"),
    ("hair_gpu_memory_budget", "low", "high"),
    ("hair_simulation_quality", "low", "high"),
    ("object_detail_distance", "1", "1"),
    ("texture_distance_all", "1", "1"),
    ("texture_distance_high_mat", "0.25", "0.25"),
    ("texture_distance_medium_mat", "0.5", "0.5"),
    ("texture_distance_low_mat", "1", "1"),
    ("texture_distance_buildings", "1", "1"),
    ("texture_distance_objects", "1", "1"),
    ("texture_distance_hd_models", "1", "1"),
    ("texture_distance_lone_hd", "1", "1"),
    ("texture_distance_distant", "2", "2"),
    ("texture_distance_far_1", "4", "4"),
    ("texture_distance_far_2", "8", "8"),
    ("texture_distance_far_3", "16", "16"),
    ("texture_distance_far_4", "32", "32"),
    ("small_cull_threshold", "1", "1"),
    ("texture_streaming_quality", "low", "medium"),
    ("lens_flares_screen_res_div_exponent", "2", "2"),
    ("people_texture_limit", "ultra", "ultra"),
    ("people_props_texture_limit", "ultra", "ultra"),
    ("pom_quality", "medium", "medium"),
    ("rt_directional_shadows", "low", "low"),
    ("rt_local_shadows", "low", "low"),
    ("rt_lod_light_shadows", "off", "off"),
    ("rt_dynamic_shadows", "on", "on"),
    ("shadow_alpha_shadow_quality", "low", "medium"),
    ("shadow_alpha_tinted_shadows", "off", "on"),
    ("shadow_grass_shadows", "low", "medium"),
    ("shadow_long_shadows", "off", "off"),
    ("shadow_particle_shadows", "on", "on"),
    ("shadow_soft_shadows", "high", "high"),
    ("ssro_sample_count", "2", "2"),
    ("transfer_queues_enabled", "on", "on"),
    ("tree_quality", "low", "medium"),
    ("tree_tessellation_enabled", "off", "off"),
    ("imposter_quality", "low", "medium"),
    ("vehicle_lod_bias", "0", "0"),
    ("vehicle_texture_limit", "medium", "ultra"),
    ("vehicle_hd_count", "0", "2"),
    ("volumetrics_lighting_quality", "low", "medium"),
    ("volumetrics_raymarch_resolution_unclamped", "off", "off"),
    ("water_lighting_quality", "high", "high"),
    ("water_reflection_res_x", "512", "512"),
    ("water_reflection_res_y", "256", "256"),
    ("water_reflection_ssr", "on", "on"),
    ("water_simulation_quality", "medium", "high"),
    ("water_surface_wave_sim_quality", "medium", "high"),
    ("water_tessellation_quality", "low", "low"),
    ("weapon_texture_limit", "low", "medium"),
    ("world_height_shadow_quality", "0", "0"),
    ("map_msaa", "off", "off"),
    ("vrs_enabled", "off", "off"),
    ("timecycle_quality", "low", "medium"),
    ("texture_level_bias", "-1.5", "0"),
];

/// Held the same on both consoles: the title's own upscaler (from 2/3 of
/// the output), no frame generation, no Reflex or Anti-Lag, full texture
/// detail, all screen effects on.
const FIXED: &[(&str, &str)] = &[
    ("upscaler", "off"),
    ("upscaler_mode", "default"),
    ("frame_generation", "off"),
    ("frame_warp", "off"),
    ("reflex", "off"),
    ("antilag2", "off"),
    ("texture_detail", "full"),
    ("vignette", "on"),
    ("lens_flare", "on"),
];

/// The section of a row of the program's file.
fn section_of(key: &str) -> Option<&'static str> {
    graphics::find(key).map(|s| s.section)
}

/// `(section, key, value)` of every line this run writes.
pub fn changes(console: Console) -> Vec<(&'static str, &'static str, &'static str)> {
    let series_x = console == Console::SeriesX;
    let section = |k: &str| section_of(k).unwrap_or("picture");
    let mut out: Vec<_> = FIXED.iter().map(|&(k, v)| (section(k), k, v)).collect();
    out.extend(
        ROWS.iter()
            .map(|&(k, s, x)| (section(k), k, if series_x { x } else { s })),
    );
    out
}

/// The launcher's own options for this run: only the tuning that keeps the
/// picture and the gates (no picture changes, no gate relaxed, no shortcut).
pub fn clean_settings(base: &Settings, console: Console) -> Settings {
    let mut s = base.clone();
    s.console = console;
    s.options
        .retain(|id| options::find(id).is_some_and(|o| o.tier == Tier::SafeTuning));
    let keep = s.options.clone();
    s.choices.retain(|id, _| keep.contains(id));
    // The console's own settings: the player's profile stays out of the run.
    s.profile_on = false;
    s
}

fn kept(path: &Path) -> PathBuf {
    ini::backup_path(path).with_extension("csr-run")
}

fn was_absent(path: &Path) -> PathBuf {
    ini::backup_path(path).with_extension("csr-run-new")
}

/// A leftover from a run that did not finish is waiting to be put back.
pub fn pending(path: &Path) -> bool {
    kept(path).is_file() || was_absent(path).is_file()
}

/// Backs up the settings file and writes the run's values.
pub fn begin(path: &Path, console: Console) -> std::io::Result<()> {
    // Never start over a leftover: the first copy is the player's.
    restore(path)?;
    if path.is_file() {
        std::fs::copy(path, kept(path))?;
    } else {
        std::fs::write(was_absent(path), b"")?;
    }
    if let Err(e) = ini::apply(path, &changes(console)) {
        let _ = restore(path);
        return Err(e);
    }
    Ok(())
}

/// Puts the player's file back (also when the run's copy is all there is).
/// Returns whether anything was restored.
pub fn restore(path: &Path) -> std::io::Result<bool> {
    let (copy, absent) = (kept(path), was_absent(path));
    if copy.is_file() {
        let bytes = std::fs::read(&copy)?;
        crate::fsutil::write_atomic(path, &bytes, None)?;
        std::fs::remove_file(&copy)?;
        let _ = std::fs::remove_file(&absent);
        return Ok(true);
    }
    if absent.is_file() {
        if path.is_file() {
            std::fs::remove_file(path)?;
        }
        std::fs::remove_file(&absent)?;
        return Ok(true);
    }
    Ok(false)
}

/// What the settings file says now, for tests and checks.
pub fn load(path: &Path) -> IniDoc {
    IniDoc::load(path).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fsutil::test_dir;

    #[test]
    fn every_row_is_a_real_setting_with_the_consoles_value() {
        for &(k, s, x) in ROWS {
            assert!(section_of(k).is_some(), "{k} is not a row");
            assert!(!s.is_empty() && !x.is_empty(), "{k}");
        }
        for &(k, _) in FIXED {
            assert!(section_of(k).is_some(), "{k}");
        }
        let mut keys: Vec<&str> = ROWS.iter().map(|r| r.0).collect();
        keys.sort_unstable();
        let n = keys.len();
        keys.dedup();
        assert_eq!(n, keys.len(), "a key twice");
        assert!(
            changes(Console::SeriesS)
                .iter()
                .any(|(s, k, v)| (*s, *k, *v) == ("picture", "lens_flare", "on"))
        );
        let get = |c: Console, key: &str| {
            changes(c)
                .into_iter()
                .find(|(_, k, _)| *k == key)
                .map(|(_, _, v)| v)
        };
        assert_eq!(get(Console::SeriesS, "resolution"), Some("1920x1080"));
        assert_eq!(get(Console::SeriesX, "resolution"), Some("3840x2160"));
        assert_eq!(get(Console::SeriesS, "tessellation"), Some("low"));
        assert_eq!(get(Console::SeriesX, "tessellation"), Some("high"));
        for c in [Console::SeriesS, Console::SeriesX] {
            assert_eq!(get(c, "frame_rate"), Some("60"));
            assert_eq!(get(c, "sync_interval"), Some("1"));
            assert_eq!(get(c, "frame_generation"), Some("off"));
            assert_eq!(get(c, "reflex"), Some("off"));
            assert_eq!(get(c, "texture_detail"), Some("full"));
            assert_eq!(get(c, "upscaler"), Some("off"));
        }
    }

    #[test]
    fn only_safe_tuning_stays_on() {
        let mut s = Settings::default();
        s.set_option("job_ring", true);
        s.set_option("anisotropy16", true);
        s.set_option("thread_layout", true);
        let c = clean_settings(&s, Console::SeriesX);
        assert_eq!(c.console, Console::SeriesX);
        assert!(c.is_on("thread_layout"));
        assert!(!c.is_on("job_ring") && !c.is_on("anisotropy16"));
        // The saved settings are untouched.
        assert!(s.is_on("job_ring"));
    }

    #[test]
    fn the_players_file_comes_back() {
        let dir = test_dir("console-test-run");
        let ini = dir.join("settings.ini");
        let own = "[picture]\nupscaler = fsr\nframe_rate = 30\n";
        std::fs::write(&ini, own).unwrap();
        begin(&ini, Console::SeriesS).unwrap();
        assert!(pending(&ini));
        let doc = load(&ini);
        assert_eq!(doc.get("upscaler"), Some("off"));
        assert_eq!(doc.get("frame_rate"), Some("60"));
        assert_eq!(doc.get("resolution"), Some("1920x1080"));
        // A second start over a leftover keeps the first copy.
        begin(&ini, Console::SeriesX).unwrap();
        assert_eq!(load(&ini).get("resolution"), Some("3840x2160"));
        assert!(restore(&ini).unwrap());
        assert_eq!(std::fs::read_to_string(&ini).unwrap(), own);
        assert!(!pending(&ini));
        assert!(!restore(&ini).unwrap());
    }

    #[test]
    fn no_file_before_means_no_file_after() {
        let dir = test_dir("console-test-run-none");
        let ini = dir.join("settings.ini");
        begin(&ini, Console::SeriesX).unwrap();
        assert!(ini.is_file());
        assert!(restore(&ini).unwrap());
        assert!(!ini.exists());
        assert!(!pending(&ini));
    }
}
