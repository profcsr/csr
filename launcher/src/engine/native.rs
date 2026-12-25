//! The native PC program (`bin\csr.exe`): where it is, its environment, and
//! the words of its log the launcher reads.
//!
//! The program is the native engine with csr's ports; it reads its own
//! `HUSTLER_*` switches ([`ENGINE_PREFIX`]), larp's ported `LARP_*` ones and
//! csr's `CSR_*` ones.
//! Every name the launcher depends on is a constant here, so a rename in the
//! program is one line in this file.
//!
//! Rules:
//! - csr's defaults are a console preset (`HUSTLER_CONSOLE`): the title's own
//!   resolution and upscaler, no frame generation. The player's own daily
//!   choices are his profile (`config::profile`), set only while it is on.
//! - What is never on is said explicitly: no mods, no update check, nothing
//!   owned that was not bought.
//! - An option that is off sets nothing.
//! - Never compile while playing: the launcher runs the compile-only mode
//!   (`HUSTLER_PC_RENDER_COMPILE`) first whenever the program, its library,
//!   its pack, the driver or a shader-keyed switch changed.

use std::path::{Path, PathBuf};

use crate::config::profile::{RowChange, RowFile};
use crate::config::{Choice, Controls, Overlay, Prompts, Settings};
use crate::engine::ini::IniDoc;
use crate::paths::Layout;
use crate::system::CpuTier;

/// The program's name.
pub const PROGRAMS: [&str; 1] = ["csr.exe"];
/// The library the program starts in, beside it (same order as [`PROGRAMS`]).
pub const LIBRARIES: [&str; 1] = ["csr_native.dll"];
/// The translated programs the renderer draws with, beside the program.
pub const PACK: &str = "render.pack";
/// The offline starter beside the program: it makes the PC program and
/// `render.pack` from the player's own game files (`status`, `prepare`).
/// It reads the game's folder, writes only into the program's, and never
/// downloads anything.
pub const STARTER: &str = "csr-starter.exe";
/// The native workspace's own tool the PC program is made with
/// (`<tool> pc-program <the game's exe> <bin\csr.exe>`).
pub const TOOLS: [&str; 1] = ["csr-native.exe"];
/// csr's own pack maker beside the program: `render.pack` made by our
/// translator (larp's AMD and NVIDIA shader fixes), with its key in
/// `render.pack.key`. When it is there it makes the pack, not the starter.
pub const PACKER: &str = "csr-pack.exe";
/// What a pack of csr-pack was made with (`csr-pack <n> <card> translator
/// <digest> switches [...] key <hex>`), beside the pack.
pub const PACK_KEY: &str = "render.pack.key";
/// The starter's note of the game build a pack is for: `<BLAKE3 of the
/// game's exe> <kind> <step> <bytes>`.
pub const PACK_NOTE: &str = "render.pack.from";
/// The step version the starter writes in [`PACK_NOTE`] (its `pack.rs`
/// `VERSION`). The launcher reads the note by build, kind and bytes alone.
pub const PACK_STEP: u32 = 4;
/// The programs a pack has none of, each with its reason (only told).
pub const PACK_MISSING: &str = "render.pack.missing.txt";
/// The engine's own list of the pipelines it creates, beside the program.
pub const PIPELINES: &str = "render.pipelines";
/// The compile-only run's log, as the build's own scripts name it.
pub const PREPARE_LOG: &str = "csr-prepare.log";
/// The D3D12 runtime the program loads from beside it (`D3D12\D3D12Core.dll`).
pub const D3D12_CORE: [&str; 2] = ["D3D12", "D3D12Core.dll"];
/// The program's own home folder under `%LOCALAPPDATA%` (its data, cache,
/// settings and logs when no folder is named).
pub const HOME: &str = "csr";
/// The program's settings file and its menu's own file, in `data\<title id>`.
pub const SETTINGS_FILE: &str = "settings.ini";
pub const MENU_FILE: &str = "menu_style.ini";
/// The program's frame-time file switch (larp's `LARP_FRAME_TIMES` format:
/// present intervals). Set for play; a program that writes it gets every
/// frame scored, one that does not leaves the 5-second figures.
pub const FRAME_TIMES: &str = "LARP_FRAME_TIMES";

/// The compile-only mode: every pipeline is compiled, then the program
/// exits. Its value is the number of threads; `1` is "all but two".
pub const COMPILE: &str = "HUSTLER_PC_RENDER_COMPILE";
/// The log's file (the program writes it itself, replacing the last one).
pub const LOG_FILE: &str = "HUSTLER_LOG_FILE";

/// The prefix of the engine's own switches (`HUSTLER_...`: in the
/// launcher's code, the profile's keys in `csr.ini`, share codes and the
/// program's environment alike).
pub const ENGINE_PREFIX: &str = "HUSTLER_";

/// Prefixes of the variables a start clears from the launcher's own
/// environment, so only csr's choices apply.
pub const CLEARED_PREFIXES: [&str; 3] = ["HUSTLER_", "LARP_", "CSR_"];

/// Log words (see the program's `render/prepare.rs`, `render/gates.rs`,
/// `render/driver.rs`, `render/fgskip.rs`, `render/submit.rs`, `session.rs`).
pub mod words {
    /// The renderer's target in the log (`csr_gpu::host`, or `csr::host`).
    pub const HOSTS: [&str; 2] = ["csr_gpu::host: ", "csr::host: "];
    /// Every few seconds while compiling: `compiling before play: 120 of 900
    /// compiled in 1.2 minutes, 14 % of the work (...)`.
    pub const PROGRESS: &str = "compiling before play: ";
    /// The compile-only run's last line when every pipeline is compiled.
    pub const ALL_COMPILED: &str = "every pipeline is compiled and there is nothing else to do";
    /// Its last line when it stopped before.
    pub const NOT_ALL_COMPILED: &str = "not every pipeline is compiled";
    /// The card's device is lost.
    pub const DEVICE_GONE: &str = "device is gone";
    /// In a progress line: `<n> of <all> were there` (compiled before).
    pub const WERE_THERE: &str = " were there";
    /// A first start on a PC with no list yet: only compute is compiled.
    pub const NO_LIST_YET: &str = "no list of the engine's pipelines is there yet";
    /// AMD's driver lost what the kept pipelines name (`render/amdcache.rs`):
    /// the next start must compile everything again before play.
    pub const AMD_CACHE_LOST: &str =
        "the driver's own cache no longer has what the kept pipelines name";
    /// Windows' Developer Mode lets programs turn the driver's shader cache off.
    pub const DEVELOPER_MODE: &str = "Developer Mode is on";
    /// Every 5 s: `runtime gates over N frames: G1 n, G2 n, G3 n, G4 n (since
    /// the start G1 n, G2 n, G3 n, G4 n); ...`.
    pub const GATES: &str = "runtime gates over ";
    /// Frame generation's receipts: `FGASSOC_SUMMARY presents=... ; shown:
    /// real=n shown_generated=n dropped_generated=n no_receipt=n`.
    pub const FG: &str = "FGASSOC_SUMMARY ";
    /// As the game ends: `card memory at the most: N MiB of a N MiB budget
    /// (the least budget N MiB), over the budget in N of N looks`.
    pub const CARD_MEMORY: &str = "card memory at the most: ";
}

/// The run's most card memory: `(most MiB, budget then MiB, looks over the
/// budget, looks)`, from its line ([`words::CARD_MEMORY`]).
pub fn card_memory_of(line: &str) -> Option<(u64, u64, u64, u64)> {
    let (_, rest) = line.split_once(words::CARD_MEMORY)?;
    let numbers: Vec<u64> = rest
        .split(|c: char| !c.is_ascii_digit())
        .filter(|w| !w.is_empty())
        .filter_map(|w| w.parse().ok())
        .collect();
    match numbers[..] {
        [most, budget, _least, over, looks] => Some((most, budget, over, looks)),
        _ => None,
    }
}

/// The program to start: the configured one, or the first of [`PROGRAMS`]
/// in `bin\` (the first name when none is there yet).
pub fn program(settings: &Settings, layout: &Layout) -> PathBuf {
    if !settings.native_engine_is_auto() {
        return layout.resolve(&settings.native_engine);
    }
    let bin = layout.bin();
    PROGRAMS
        .iter()
        .map(|n| bin.join(n))
        .find(|p| p.is_file())
        .unwrap_or_else(|| bin.join(PROGRAMS[0]))
}

/// The library beside `program`: the one of the same name family first.
pub fn library(program: &Path) -> Option<PathBuf> {
    let dir = program.parent()?;
    let name = program
        .file_name()
        .map(|n| n.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    let first = PROGRAMS.iter().position(|p| *p == name).unwrap_or(0);
    let order = std::iter::once(first).chain((0..LIBRARIES.len()).filter(|i| *i != first));
    order.map(|i| dir.join(LIBRARIES[i])).find(|p| p.is_file())
}

/// The pack beside `program`.
pub fn pack(program: &Path) -> PathBuf {
    program
        .parent()
        .map(|d| d.join(PACK))
        .unwrap_or_else(|| PathBuf::from(PACK))
}

/// The library a start uses: the one beside the program (the first name of
/// its family when none is there yet).
pub fn library_target(program: &Path) -> PathBuf {
    library(program).unwrap_or_else(|| {
        let dir = program.parent().unwrap_or(Path::new(""));
        let name = program
            .file_name()
            .map(|n| n.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default();
        let i = PROGRAMS.iter().position(|p| *p == name).unwrap_or(0);
        dir.join(LIBRARIES[i])
    })
}

/// The fastest CPU tier build of the library this processor runs, when the
/// release ships them: `<program folder>\cpu\<tier>\<library>`, the highest
/// tier at or below `cpu`. The launcher copies it beside the program before
/// a start (as larp's tier builds). `None`: the library beside it runs.
pub fn tier_library(program: &Path, cpu: CpuTier) -> Option<(PathBuf, CpuTier)> {
    let dir = program.parent()?;
    let name = library_target(program).file_name()?.to_owned();
    CpuTier::ALL
        .iter()
        .rev()
        .filter(|t| **t <= cpu)
        .map(|t| (dir.join("cpu").join(t.dir_name()).join(&name), *t))
        .find(|(p, _)| p.is_file())
}

/// The files whose identity keys prepared pipelines: the program, its
/// library (the tier build that will be copied in, when there is one), its
/// pack and the D3D12 runtime beside it (each that is there).
pub fn identity_files(program: &Path, cpu: CpuTier) -> Vec<PathBuf> {
    let mut out = vec![program.to_path_buf()];
    match tier_library(program, cpu) {
        Some((source, _)) => out.push(source),
        None => out.extend(library(program)),
    }
    let p = pack(program);
    if p.is_file() {
        out.push(p);
    }
    let core = d3d12_core(program);
    if core.is_file() {
        out.push(core);
    }
    out
}

/// The D3D12 runtime beside `program`.
pub fn d3d12_core(program: &Path) -> PathBuf {
    let dir = program.parent().unwrap_or(Path::new(""));
    dir.join(D3D12_CORE[0]).join(D3D12_CORE[1])
}

/// The program's own home (`%LOCALAPPDATA%\csr`), when Windows names the folder.
pub fn own_home() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA")
        .filter(|p| !p.is_empty())
        .map(|p| PathBuf::from(p).join(HOME))
}

/// Where the program's data and cache are for these settings: its own home
/// for the native program kept there (the default), else `None` (the
/// launcher's folder).
pub fn home_for(settings: &Settings) -> Option<PathBuf> {
    (settings.native_data == crate::config::DataHome::Own)
        .then(own_home)
        .flatten()
}

/// One file a build folder should have.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BuildFile {
    /// The path as shown, inside `bin` (`csr.exe`, `fsr\...`).
    pub name: &'static str,
    pub found: bool,
    /// Play needs it (else it only turns a feature on: FSR, XeSS).
    pub needed: bool,
}

/// A build folder, checked: its `bin` and what is in it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BuildCheck {
    pub bin: PathBuf,
    pub files: Vec<BuildFile>,
    /// The program can make `render.pack` on this PC when it is not there.
    pub can_make_pack: bool,
}

impl BuildCheck {
    /// Everything play needs is there (the pack, or the starter to make it).
    pub fn ok(&self) -> bool {
        self.files
            .iter()
            .all(|f| f.found || !f.needed || (f.name == PACK && self.can_make_pack))
    }
    pub fn program(&self) -> PathBuf {
        self.bin.join(PROGRAMS[0])
    }
    /// The files that are missing and needed.
    pub fn missing(&self) -> Vec<&'static str> {
        self.files
            .iter()
            .filter(|f| !f.found && f.needed && !(f.name == PACK && self.can_make_pack))
            .map(|f| f.name)
            .collect()
    }
    pub fn has(&self, name: &str) -> bool {
        self.files.iter().any(|f| f.name == name && f.found)
    }
}

/// The files of a build, in `bin`: needed first, then the upscaler and
/// frame generation libraries.
pub const BUILD_FILES: &[(&str, bool)] = &[
    ("csr.exe", true),
    ("csr_native.dll", true),
    (PACK, true),
    ("D3D12\\D3D12Core.dll", true),
    ("fsr\\amd_fidelityfx_loader_dx12.dll", false),
    ("fsr\\amd_fidelityfx_upscaler_dx12.dll", false),
    ("fsr\\amd_fidelityfx_framegeneration_dx12.dll", false),
    ("xess\\libxess.dll", false),
    ("xess\\libxess_fg.dll", false),
    ("xess\\libxell.dll", false),
];

/// Checks a build folder: one with `bin\csr.exe` (as a build's own folder
/// is laid out), or a `bin` folder itself.
pub fn check_build(folder: &Path) -> BuildCheck {
    let bin = if folder.join(PROGRAMS[0]).is_file() || !folder.join("bin").is_dir() {
        folder.to_path_buf()
    } else {
        folder.join("bin")
    };
    let files = BUILD_FILES
        .iter()
        .map(|&(name, needed)| BuildFile {
            name,
            found: bin.join(name).is_file(),
            needed,
        })
        .collect();
    BuildCheck {
        can_make_pack: bin.join(STARTER).is_file(),
        bin,
        files,
    }
}

/// FSR's libraries for `program`: the `fsr` folder beside it (where the
/// program looks by itself) or, in an older layout, beside it.
pub fn fsr_dir(program: &Path) -> Option<PathBuf> {
    let dir = program.parent()?;
    [dir.join("fsr"), dir.to_path_buf()]
        .into_iter()
        .find(|d| d.join("amd_fidelityfx_loader_dx12.dll").is_file())
}

/// The starter beside the program.
pub fn starter(program: &Path) -> PathBuf {
    program
        .parent()
        .map(|d| d.join(STARTER))
        .unwrap_or_else(|| PathBuf::from(STARTER))
}

/// The tool the PC program is made with, beside the program (the first of
/// [`TOOLS`] that is there, else the first name).
pub fn tool(program: &Path) -> PathBuf {
    let dir = program.parent().unwrap_or(Path::new(""));
    TOOLS
        .iter()
        .map(|t| dir.join(t))
        .find(|p| p.is_file())
        .unwrap_or_else(|| dir.join(TOOLS[0]))
}

/// csr's pack maker beside the program, when it is there.
pub fn packer(program: &Path) -> Option<PathBuf> {
    let p = program.parent()?.join(PACKER);
    p.is_file().then_some(p)
}

/// The kind of card csr-pack makes the programs for (`nvidia-32`,
/// `amd-64-rdna2`, `amd-32-rdna3`, ...), from the starter's kind
/// (`amd-64`, `amd-32`, `nvidia-32`) and its card (`<name> (vendor:device,
/// MiB)`). An AMD card's architecture is its device id's, else its name's
/// (RX 6000 RDNA 2, RX 7000 RDNA 3, RX 9000 RDNA 4). `None`: not a card
/// csr's native renderer supports (RX 5000 and older, Intel, others).
pub fn pack_card(kind: &str, card: &str) -> Option<String> {
    let kind = kind.trim();
    if kind == "nvidia-32" {
        return Some(kind.to_string());
    }
    let lanes = match kind {
        "amd-64" => 64,
        "amd-32" => 32,
        _ => return None,
    };
    let device = card
        .rfind('(')
        .and_then(|i| card[i + 1..].split([',', ')']).next())
        .and_then(|ids| ids.split_once(':'))
        .filter(|(v, _)| v.trim().eq_ignore_ascii_case("1002"))
        .and_then(|(_, d)| u32::from_str_radix(d.trim(), 16).ok());
    let by_id = device.and_then(|d| match d {
        // Navi 21-24 (RX 6000).
        0x73A0..=0x73FF | 0x7420..=0x743F => Some("rdna2"),
        // Navi 31-33 (RX 7000).
        0x7440..=0x749F => Some("rdna3"),
        // Navi 44 and 48 (RX 9000).
        0x7550..=0x75FF => Some("rdna4"),
        _ => None,
    });
    let name = card.rfind(" (").map_or(card, |i| &card[..i]);
    let arch = by_id.or(
        match crate::system::GpuFamily::from_name(crate::system::GpuVendor::Amd, name) {
            crate::system::GpuFamily::Rdna2 => Some("rdna2"),
            crate::system::GpuFamily::Rdna3 => Some("rdna3"),
            crate::system::GpuFamily::Rdna4 => Some("rdna4"),
            _ => None,
        },
    )?;
    Some(format!("amd-{lanes}-{arch}"))
}

/// A card kind named by hand (`CSR_PACK_CARD`), when it is one csr-pack
/// knows.
pub fn pack_card_asked(word: &str) -> Option<String> {
    let w = word.trim().to_ascii_lowercase();
    let ok = w == "nvidia-32"
        || ["amd-64-", "amd-32-"].iter().any(|p| {
            w.strip_prefix(p)
                .is_some_and(|a| matches!(a, "rdna2" | "rdna3" | "rdna4"))
        });
    ok.then_some(w)
}

/// The starter's note of a pack: `<build> <kind> <step> <bytes>`.
pub fn pack_note(build: &str, kind: &str, bytes: u64) -> String {
    format!("{build} {kind} {PACK_STEP} {bytes}")
}

/// Whether a note says the pack of `bytes` is for this game build and kind
/// (the step version is the starter's own business).
pub fn pack_note_fits(note: &str, build: &str, kind: &str, bytes: u64) -> bool {
    let w: Vec<&str> = note.split_whitespace().collect();
    w.len() == 4
        && w[0].eq_ignore_ascii_case(build)
        && w[1] == kind
        && w[3].parse::<u64>().ok() == Some(bytes)
}

/// The program's file for menu rows of `file`, in the title's data folder.
pub fn row_file(title_data: &Path, file: RowFile) -> PathBuf {
    title_data.join(match file {
        RowFile::Settings => SETTINGS_FILE,
        RowFile::Menu => MENU_FILE,
    })
}

/// A launcher option whose native part is a row of the program's own files
/// (as for the profile, a variable would fix the row in the in-game menu).
#[derive(Clone, Copy, Debug)]
pub struct OptionRow {
    pub option: &'static str,
    pub file: RowFile,
    /// The `settings.ini` section (empty for the menu's file).
    pub section: &'static str,
    pub key: &'static str,
    /// The row's word while the option is on (a choice option writes its
    /// chosen value instead), and the program's own word.
    pub on: &'static str,
    pub off: &'static str,
}

const fn menu_row(
    option: &'static str,
    key: &'static str,
    on: &'static str,
    off: &'static str,
) -> OptionRow {
    OptionRow {
        option,
        file: RowFile::Menu,
        section: "",
        key,
        on,
        off,
    }
}

/// A `settings.ini` row of the F10 menu: `on`, or `off` (an explicit off,
/// so the program puts back what its `on` did).
const fn f10_row(option: &'static str) -> OptionRow {
    OptionRow {
        option,
        file: RowFile::Settings,
        section: "picture",
        key: option,
        on: "on",
        off: "off",
    }
}

/// The options written as rows, never as variables, so the in-game menu
/// keeps changing them: 16x filtering is the menu's `aniso` row
/// (`menu_style.ini`; `0` is the engine's own filter); ReBAR off and the
/// mouse and driving rows and every engine switch with an F1 start row
/// (`panels/f1/extra.rs` STARTS, handed over by `panels/f1/base/begin.rs`)
/// are F1 rows of `menu_style.ini`; the weather fix, AMD Ray Regeneration,
/// full-grid reflections and OptiScaler are F10 rows of `settings.ini`. All
/// read at the start.
pub const OPTION_ROWS: &[OptionRow] = &[
    menu_row("anisotropy16", "aniso", "16", "0"),
    f10_row("weather_fix"),
    f10_row("fsr_ray_regen"),
    f10_row("full_reflections"),
    f10_row("optiscaler"),
    // `HUSTLER_GPU_UPLOAD`'s row (`LARP_NO_REBAR=1` is the same run).
    menu_row("no_rebar", "rebar", "0", "1"),
    menu_row("flight_mouse", "flight_mouse", "1", "0"),
    menu_row("map_wheel_invert", "map_wheel_invert", "1", "0"),
    menu_row("wheel_radial_panels", "wheel_radial_panels", "1", "0"),
    menu_row("gas_ramp", "gas_ramp", "", "0"),
    menu_row("smooth_steering", "smooth_steering", "", "0"),
    menu_row("ads_sensitivity", "ads_sensitivity", "", "1"),
    menu_row("stick_drag_range", "stick_drag_range", "", "0"),
    // The F1 start rows of the engine's switches (each hands its variable
    // over at the next start; empty leaves the switch at its own default).
    // Off by default, the row's `1` while on:
    menu_row("audio_mmcss", "audio_mmcss", "1", ""),
    menu_row("dstorage_shield", "dstorage_shield", "1", ""),
    menu_row("reshade", "reshade", "1", ""),
    menu_row("hair_shadow_fix", "hair_shadow_fix", "1", ""),
    menu_row("mip_bias_floor", "mip_bias_floor", "1", ""),
    menu_row("rt_experimental", "rt_experimental", "1", ""),
    menu_row("rain_linear", "rain_linear", "1", ""),
    menu_row("allow_taa_off", "allow_taa_off", "1", ""),
    menu_row("sampler_point_mip", "sampler_point_mip_aniso", "1", ""),
    menu_row("dlss_mask_combine", "dlss_mask_combine", "1", ""),
    menu_row("rr_sanitize", "rr_sanitize_color", "1", ""),
    menu_row("rr_specular_motion", "rr_specular_motion", "1", ""),
    menu_row("rr_water", "rr_water", "1", ""),
    menu_row("fg_reset_guard", "fg_reset_guard", "1", ""),
    menu_row("hdr_refresh", "hdr_refresh", "1", ""),
    menu_row("audio_pacer_hires", "audio_pacer_hires", "1", ""),
    menu_row("frame_waitable_timer", "frame_waitable_timer", "1", ""),
    menu_row("load_hand_over", "load_hand_over", "1", ""),
    menu_row("title_guards", "title_guards", "1", ""),
    menu_row("fsr_rr_validation", "ray_regen_validation", "1", ""),
    // The row of `LARP_RR_RAW` spells its default `0`:
    menu_row("rr_raw", "rr_raw", "1", "0"),
    // On by default, the row's `0` while the option is on:
    menu_row("ime_keep", "ime_detach", "0", ""),
    menu_row("open_as_set", "window_place", "0", ""),
    menu_row("d16_bias_off", "d16_bias", "0", ""),
    menu_row("far_fence_off", "window_fence", "0", ""),
    menu_row("tree_fix_off", "tree_fix", "0", ""),
    menu_row("reflection_tiles_off", "reflection_tiles", "0", ""),
    menu_row(
        "ultra_reflection_upscale_off",
        "ultra_reflection_upscale",
        "0",
        "",
    ),
    menu_row("water_full_record_off", "water_full_record", "0", ""),
    menu_row("dlss_jitter_area", "dlss_jitter_floor", "0", ""),
    menu_row("entry_type_guard_off", "entry_type_guard", "0", ""),
    menu_row("frame_batch_guard_off", "frame_batch_guard", "0", ""),
    menu_row("pool_full_guard_off", "pool_full_guard", "0", ""),
    menu_row("node_lock_pair_off", "node_lock_pair", "0", ""),
    menu_row("scene_queue_room_off", "scene_queue_room", "0", ""),
    menu_row("exit_game_off", "exit_game", "0", ""),
    menu_row("mouse_reclaim_off", "mouse_reclaim", "0", ""),
    menu_row("pad_taps_off", "pad_taps", "0", ""),
    menu_row("jobpool_log_off", "jobpool_log", "0", ""),
    menu_row("stall_removed_check_off", "stall_removed_check", "0", ""),
    menu_row("title_watchdog_off", "title_watchdog", "0", ""),
    // Choices, written as the row's own value:
    menu_row("gpu_awake_light", "gpu_awake_light", "", ""),
    menu_row("monitor", "monitor", "", ""),
    menu_row("menu_keys", "menu_keys", "", ""),
    menu_row("overlay_key", "overlay_key", "", ""),
    menu_row("dlss_keep_sr", "dlss_keep_sr", "", ""),
    menu_row("kept_textures", "kept_mib", "", ""),
    menu_row("dstorage_memprio", "dstorage_memprio", "", ""),
    menu_row("rt_ultra", "rt_ultra", "", ""),
    menu_row("rain_sky", "rain_sky", "", ""),
    menu_row("stream_speed_rule", "stream_speed_rule", "", ""),
    menu_row("frame_warp_own", "frame_warp_own", "", ""),
    menu_row("jobpool_scale", "jobpool_scale", "", ""),
    menu_row("load_poll", "load_poll_us", "", ""),
    menu_row("ultra_probe_atlas", "ultra_probe_atlas", "", ""),
    menu_row("driver_cache_trim", "driver_cache_trim", "", ""),
    menu_row("bg_mode", "d3d12_bg_mode", "", ""),
    menu_row("view_finish_guard", "view_finish_guard", "", ""),
    menu_row("fsr_rr_bypass", "ray_regen_bypass", "", ""),
    menu_row("fsr_rr_diffuse_hit", "ray_regen_diffuse_hit", "", ""),
    menu_row("fsr_rr_max_radiance", "ray_regen_max_radiance", "", ""),
    menu_row("fsr_rr_split", "ray_regen_split", "", ""),
    menu_row("fsr_rr_stability", "ray_regen_stability", "", ""),
    menu_row("rain_exponent", "rain_linear_exp", "", ""),
    menu_row("node_wait", "node_wait_s", "", ""),
    menu_row("stall_watch", "stall_s", "", ""),
    menu_row("kept_seconds", "kept_seconds", "", ""),
];

/// The option's row, if it is one.
pub fn row_of_option(option: &str) -> Option<&'static OptionRow> {
    OPTION_ROWS.iter().find(|r| r.option == option)
}

/// The row change for an option turned `on` or off (`None`: not a row).
/// A choice option turned on takes its first choice's value here.
pub fn option_row(option: &str, on: bool) -> Option<RowChange> {
    let r = row_of_option(option)?;
    let o = crate::config::options::find(option)?;
    let word = match (on, o.choices.first()) {
        (false, _) => r.off,
        (true, Some((_, v))) => v,
        (true, None) => r.on,
    };
    Some((r.file, r.section, r.key, word.to_string()))
}

/// The row change for a choice option set to `choice` (`None`: off, the
/// program's own word).
pub fn option_choice_row(option: &str, choice: Option<&str>) -> Option<RowChange> {
    let r = row_of_option(option)?;
    let o = crate::config::options::find(option)?;
    let word = match choice {
        None => r.off,
        Some(c) => o.choice_value(c)?,
    };
    Some((r.file, r.section, r.key, word.to_string()))
}

/// The word the option's row has while the settings have it as they are.
fn row_word(r: &OptionRow, settings: &Settings) -> &'static str {
    let Some(o) = crate::config::options::find(r.option) else {
        return r.off;
    };
    if !settings.is_on(o.id) {
        return r.off;
    }
    match settings.choice_of(o.id).and_then(|c| o.choice_value(c)) {
        Some(v) => v,
        None => r.on,
    }
}

/// Whether a row's word is one the option writes while on.
fn is_on_word(r: &OptionRow, word: &str) -> bool {
    let word = word.trim();
    match crate::config::options::find(r.option) {
        Some(o) if !o.choices.is_empty() => o.choices.iter().any(|(_, v)| *v == word),
        _ => word == r.on,
    }
}

/// The option rows a start writes: an option on gets its word; one off puts
/// back the program's own where the file still holds one of the option's
/// words. After a session the options follow the files ([`sync_options`]),
/// so a row at the option's word with the option off was turned off here
/// since.
fn option_start_rows(
    settings: &Settings,
    word: impl Fn(RowFile, &str) -> Option<String>,
) -> Vec<RowChange> {
    OPTION_ROWS
        .iter()
        .filter_map(|r| {
            let on = settings.is_on(r.option);
            let held = word(r.file, r.key).is_some_and(|w| is_on_word(r, &w));
            (on || held).then(|| (r.file, r.section, r.key, row_word(r, settings).to_string()))
        })
        .collect()
}

/// What a start writes into the program's files: the option rows, the
/// profile's rows (while it is on; written after, so a profile field wins
/// over an option of the same row), and the intro skipped when the
/// launcher skips it and the settings file leaves it at the program's own
/// value. `settings_doc` and `menu_doc` are the files as they are now. A
/// safe start leaves the options beyond safe tuning out, so their rows get
/// the program's own words ([`Settings::without_risky`]).
pub fn start_rows(
    settings: &Settings,
    safe: bool,
    settings_doc: &IniDoc,
    menu_doc: &IniDoc,
) -> Vec<RowChange> {
    let mut out = Vec::new();
    let options = if safe {
        settings.without_risky()
    } else {
        settings.clone()
    };
    out.extend(option_start_rows(&options, |file, key| {
        match file {
            RowFile::Settings => settings_doc,
            RowFile::Menu => menu_doc,
        }
        .get(key)
        .map(str::to_string)
    }));
    out.extend(settings.profile_rows(safe));
    if settings.skip_intro && settings_doc.value("skip_intro") == "default" {
        out.push((RowFile::Settings, "picture", "skip_intro", "on".to_string()));
    }
    out
}

/// Writes row changes into the program's files (each file backed up first,
/// written atomically, comments kept). Returns whether a file changed.
pub fn write_rows(title_data: &Path, changes: &[RowChange]) -> std::io::Result<bool> {
    let mut changed = false;
    for file in [RowFile::Settings, RowFile::Menu] {
        let these: Vec<(&str, &str, &str)> = changes
            .iter()
            .filter(|(f, ..)| *f == file)
            .map(|(_, sec, k, v)| (*sec, *k, v.as_str()))
            .collect();
        if !these.is_empty() {
            changed |= crate::engine::ini::apply(&row_file(title_data, file), &these)?;
        }
    }
    Ok(changed)
}

/// After a session: the profile takes what the program's files say now.
/// Returns whether the profile changed.
pub fn sync_profile(settings: &mut Settings, title_data: &Path) -> bool {
    if !settings.profile_on {
        return false;
    }
    let read = |f| IniDoc::load(&row_file(title_data, f)).unwrap_or_default();
    let (ini, menu) = (read(RowFile::Settings), read(RowFile::Menu));
    crate::config::profile::sync_from_rows(&mut settings.profile, |file, key| {
        match file {
            RowFile::Settings => &ini,
            RowFile::Menu => &menu,
        }
        .get(key)
        .map(str::to_string)
    })
}

/// After a session: each option written as a row ([`OPTION_ROWS`]) takes
/// what its row says now (on at its word, off at any other; a file with no
/// line leaves it), so a change made in the game's menu stays. After a safe
/// start (`safe`) the options it left out stay as they are: the next start
/// writes them again. Returns whether an option changed.
pub fn sync_options(settings: &mut Settings, title_data: &Path, safe: bool) -> bool {
    let mut changed = false;
    for r in OPTION_ROWS {
        let doc = IniDoc::load(&row_file(title_data, r.file)).unwrap_or_default();
        let Some(word) = doc.get(r.key) else {
            continue;
        };
        let Some(o) = crate::config::options::find(r.option) else {
            continue;
        };
        if safe && o.tier.is_risky() {
            continue;
        }
        let before = (settings.is_on(o.id), settings.choice_of(o.id));
        if o.choices.is_empty() {
            settings.set_option(o.id, word.trim() == r.on);
        } else {
            let picked = o
                .choices
                .iter()
                .find(|(_, v)| *v == word.trim())
                .map(|(c, _)| *c);
            settings.set_choice(o.id, picked);
        }
        changed |= (settings.is_on(o.id), settings.choice_of(o.id)) != before;
    }
    changed
}

/// What the starter says of the pack (`pack=` of `csr-starter status`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PackState {
    Ready,
    /// Put there by hand (no note): the program takes it as it is.
    ByHand,
    Missing,
    /// Made for another game build, card kind or step version.
    Other,
}

/// `csr-starter status`: the card the program takes, its pack kind, and
/// whether the PC program and the pack are there for this game build.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PackStatus {
    /// The card, as the starter names it (`name (vendor:device, MiB)`).
    pub card: String,
    /// The pack kind: `amd-64`, `amd-32` or `nvidia-32`.
    pub kind: String,
    pub program: bool,
    pub pack: PackState,
    pub ready: bool,
    /// The BLAKE3 of the game's executable (`build=`): the game build.
    pub build: String,
    /// The pack of csr's own maker, when it is beside the program.
    pub ours: Option<OurPack>,
}

/// What csr-pack says of the pack beside the program.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OurPack {
    /// The card kind it makes programs for (`amd-64-rdna2`).
    pub card: String,
    /// The key a pack made now would have (`csr-pack --key`).
    pub key: String,
    /// What `render.pack.key` says (`None`: no file).
    pub file_key: Option<String>,
    /// What `render.pack.from` says (`None`: no file).
    pub note: Option<String>,
}

impl OurPack {
    /// The pack was made with this translator, these switches and this card.
    pub fn key_fits(&self) -> bool {
        self.file_key.as_deref().map(str::trim) == Some(self.key.trim())
    }
    /// The 32 hex digits at the end of a key line (`... key <hex>`).
    pub fn short(key: &str) -> &str {
        key.trim().rsplit(' ').next().unwrap_or("")
    }
}

/// The pack's state with csr's own maker: the starter says whether a whole
/// pack is there (and the PC program); the key says whether it was made
/// with this translator, its switches and this card; the note whether it is
/// for this game build (no note: put there by hand, the key decides).
pub fn with_ours(mut s: PackStatus, ours: OurPack, bytes: u64) -> PackStatus {
    if s.pack != PackState::Missing {
        let note_fits = ours
            .note
            .as_deref()
            .is_none_or(|n| pack_note_fits(n, &s.build, &s.kind, bytes));
        s.pack = match (ours.key_fits(), note_fits, ours.note.is_some()) {
            (true, true, true) => PackState::Ready,
            (true, true, false) => PackState::ByHand,
            _ => PackState::Other,
        };
    }
    s.ready = s.program && matches!(s.pack, PackState::Ready | PackState::ByHand);
    s.ours = Some(ours);
    s
}

/// Reads `csr-starter status`'s `key=value` lines.
pub fn status_of(text: &str) -> Option<PackStatus> {
    let get = |key: &str| {
        text.lines()
            .find_map(|l| l.trim().strip_prefix(key)?.strip_prefix('='))
            .map(str::trim)
    };
    let pack = match get("pack")? {
        "ready" => PackState::Ready,
        "by-hand" => PackState::ByHand,
        "missing" => PackState::Missing,
        _ => PackState::Other,
    };
    Some(PackStatus {
        card: get("card").unwrap_or_default().to_string(),
        kind: get("kind").unwrap_or_default().to_string(),
        program: get("program")? == "present",
        pack,
        ready: get("ready")? == "yes",
        build: get("build").unwrap_or_default().to_string(),
        ours: None,
    })
}

/// `csr-starter prepare`'s progress line: `pack <done>/<total>`.
pub fn pack_progress_of(line: &str) -> Option<(u64, u64)> {
    let (done, total) = line.trim().strip_prefix("pack ")?.split_once('/')?;
    Some((done.trim().parse().ok()?, total.trim().parse().ok()?))
}

/// csr-pack's progress (on its error output): `<done> of <all>, <s> s`.
pub fn packer_progress_of(line: &str) -> Option<(u64, u64)> {
    let (head, rest) = line.trim().split_once(", ")?;
    rest.strip_suffix(" s")?.trim().parse::<f64>().ok()?;
    let (done, all) = head.split_once(" of ")?;
    Some((done.trim().parse().ok()?, all.trim().parse().ok()?))
}

/// The compile-only line's `<there> of <wanted> were there` and `<n> cannot be`.
pub fn there_of(line: &str) -> Option<(u64, u64, u64)> {
    let at = line.find(words::WERE_THERE)?;
    let head = &line[..at];
    let mut w = head.rsplit(' ');
    let wanted: u64 = w.next()?.parse().ok()?;
    (w.next()? == "of").then_some(())?;
    let there: u64 = w.next()?.parse().ok()?;
    let rest = &line[at + words::WERE_THERE.len()..];
    let failed = rest
        .split_once(" cannot be")
        .and_then(|(h, _)| h.rsplit([' ', ',']).next()?.parse().ok())
        .unwrap_or(0);
    Some((there, wanted, failed))
}

/// What a start in `mode` sets, besides the options (see `env::env_vars`).
/// `log` is the file the program writes its log to (absolute).
pub fn base_vars(
    settings: &Settings,
    layout: &Layout,
    program: &Path,
    log: &Path,
    prepare: bool,
    safe: bool,
) -> Vec<(String, String)> {
    let mut env: Vec<(String, String)> = Vec::new();
    let mut set = |k: &str, v: String| env.push((k.to_string(), v));
    let dir = program
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| layout.bin());

    // Folders: everything in the launcher's folder, nothing in AppData.
    // The game's folder (that of a chosen executable, when one is set).
    let game = settings.game_folder();
    if !game.as_os_str().is_empty() {
        set("HUSTLER_GAME_DIR", game.display().to_string());
    }
    set("HUSTLER_DATA_DIR", layout.data().display().to_string());
    set("HUSTLER_CACHE_DIR", layout.cache().display().to_string());
    set(
        "HUSTLER_PC_RENDER_PACK",
        pack(program).display().to_string(),
    );
    set(LOG_FILE, log.display().to_string());
    // FSR's DLLs: the program finds its own `fsr` folder; only an older
    // layout with them beside the program is named.
    if fsr_dir(program).is_some_and(|d| d == dir) {
        set("LARP_FSR_PATH", dir.display().to_string());
    }

    // The preset (csr's defaults).
    set("HUSTLER_CONSOLE", settings.console.key().to_string());
    // The player profile picked in the launcher (unset, the program's own
    // picker asks at the start when there is more than one).
    set("HUSTLER_PROFILE", settings.player_id().to_string());

    // Crash reports name the command a lost card was on (small cost).
    set("HUSTLER_D3D12_DRED", "1".to_string());
    // The compile window has no "Play now": the launcher compiles first.
    set("LARP_NO_PLAY_NOW", "1".to_string());
    // csr's own F9/F10 look (its default, said so it shows).
    set("CSR_OVERLAY", "1".to_string());

    // Controller, overlay. (The window mode, the intro and every picture
    // choice are rows of the program's menu: the launcher writes them into
    // its settings file, so the menu can still change them. A variable
    // would fix the row.)
    if settings.controls != Controls::Auto {
        set("HUSTLER_CONTROLS", settings.controls.key().to_string());
    }
    if settings.prompts != Prompts::Auto {
        set("HUSTLER_PROMPTS", settings.prompts.key().to_string());
    }
    if !settings.ds_triggers {
        set("HUSTLER_DS_TRIGGERS", "0".to_string());
    }
    if !settings.ds_haptics {
        set("HUSTLER_DS_HAPTICS", "0".to_string());
    }
    if !settings.achievements {
        set("HUSTLER_ACHIEVEMENTS", "0".to_string());
    }
    if settings.overlay != Overlay::Off {
        set("CSR_PERF_OVERLAY", settings.overlay.key().to_string());
    }
    // The player's own profile, while it is on: the fields without a menu row.
    for (k, v) in settings.profile_vars(safe) {
        set(k, v);
    }
    // A safe start runs without frame generation, whatever the files say
    // (for this start only: the files are not changed).
    if safe {
        set("HUSTLER_FRAME_GENERATION", "off".to_string());
    }

    if prepare {
        // Compile every pipeline, then exit; `1` = all threads but two.
        set(COMPILE, "1".to_string());
    }
    env
}

/// The compile-only mode's progress line: `(made, of, percent of the work)`.
pub fn progress_of(line: &str) -> Option<(u64, u64, f32)> {
    let rest = &line[line.find(words::PROGRESS)? + words::PROGRESS.len()..];
    let mut it = rest.split_whitespace();
    let made: u64 = it.next()?.parse().ok()?;
    (it.next()? == "of").then_some(())?;
    let of: u64 = it.next()?.parse().ok()?;
    let at = rest.find(" % of the work")?;
    let head = &rest[..at];
    let start = head.rfind(' ').map(|i| i + 1).unwrap_or(0);
    let percent: f32 = head[start..].parse().ok()?;
    Some((made, of, percent))
}

/// The gates' line: `(this window [G1..G4], since the start [G1..G4], frames)`.
pub fn gates_of(line: &str) -> Option<([u64; 4], [u64; 4], u64)> {
    let rest = &line[line.find(words::GATES)? + words::GATES.len()..];
    let frames = rest.split_whitespace().next()?.parse().ok()?;
    let four = |text: &str| -> Option<[u64; 4]> {
        let mut out = [0u64; 4];
        for (i, g) in ["G1 ", "G2 ", "G3 ", "G4 "].iter().enumerate() {
            let at = text.find(g)? + g.len();
            let digits: String = text[at..]
                .chars()
                .take_while(|c| c.is_ascii_digit() || *c == ',')
                .filter(char::is_ascii_digit)
                .collect();
            out[i] = digits.parse().ok()?;
        }
        Some(out)
    };
    let (window, total) = match rest.find("(since the start ") {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, rest),
    };
    Some((four(window)?, four(total)?, frames))
}

/// Frame generation's receipts in one summary line.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Receipts {
    pub presents: u64,
    /// The engine's own pictures shown.
    pub real: u64,
    /// Generated pictures shown.
    pub generated: u64,
    /// Generated pictures made or due and never shown.
    pub dropped: u64,
    /// Presents of which nothing is known to be shown.
    pub no_receipt: u64,
}

impl Receipts {
    pub fn add(&mut self, o: Receipts) {
        self.presents += o.presents;
        self.real += o.real;
        self.generated += o.generated;
        self.dropped += o.dropped;
        self.no_receipt += o.no_receipt;
    }
}

pub fn receipts_of(line: &str) -> Option<Receipts> {
    let rest = &line[line.find(words::FG)? + words::FG.len()..];
    let get = |name: &str| -> Option<u64> {
        let key = format!("{name}=");
        let at = rest
            .match_indices(&key)
            .find(|(i, _)| *i == 0 || rest.as_bytes()[i - 1] == b' ')?
            .0
            + key.len();
        let digits: String = rest[at..]
            .chars()
            .take_while(char::is_ascii_digit)
            .collect();
        digits.parse().ok()
    };
    Some(Receipts {
        presents: get("presents")?,
        real: get("real").unwrap_or(0),
        generated: get("shown_generated").unwrap_or(0),
        dropped: get("dropped_generated").unwrap_or(0),
        no_receipt: get("no_receipt").unwrap_or(0),
    })
}

/// The F1 start rows of the native program that hand an engine switch over
/// at the next start, copied from csr's `panels/f1/extra.rs` STARTS
/// (`Store::Menu`, `first: Some(..)`) and `panels/f1/base/begin.rs` ROWS: the
/// row, its switch and its values (the first is the row's default; empty
/// leaves the switch unset, at its own default).
#[cfg(test)]
pub(crate) const F1_START_ROWS: &[(&str, &str, &[&str])] = &[
    ("rr_raw", "LARP_RR_RAW", &["0", "1"]),
    ("allow_taa_off", "LARP_ALLOW_TAA_OFF", &["", "1"]),
    ("mip_bias_floor", "LARP_MIP_BIAS_FLOOR", &["", "1"]),
    ("tree_fix", "LARP_TREE_FIX", &["", "0"]),
    (
        "sampler_point_mip_aniso",
        "LARP_SAMPLER_POINT_MIP_ANISO",
        &["", "1"],
    ),
    ("window_fence", "LARP_WINDOW_FENCE", &["", "0"]),
    ("rt_ultra", "LARP_RT_ULTRA", &["", "crisp", "max", "raw"]),
    ("rt_experimental", "LARP_RT_EXPERIMENTAL", &["", "1"]),
    ("reflection_tiles", "LARP_REFLECTION_TILES", &["", "0"]),
    (
        "ultra_reflection_upscale",
        "LARP_ULTRA_REFLECTION_UPSCALE",
        &["", "0"],
    ),
    ("ultra_probe_atlas", "LARP_ULTRA_PROBE_ATLAS", &["", "32"]),
    ("rr_water", "LARP_RR_WATER", &["", "1"]),
    ("rr_specular_motion", "LARP_RR_SPECULAR_MOTION", &["", "1"]),
    ("rr_sanitize_color", "LARP_RR_SANITIZE_COLOR", &["", "1"]),
    ("dlss_mask_combine", "LARP_DLSS_MASK_COMBINE", &["", "1"]),
    ("dlss_jitter_floor", "LARP_DLSS_JITTER_FLOOR", &["", "0"]),
    ("dlss_keep_sr", "LARP_DLSS_KEEP_SR", &["", "1", "0"]),
    ("monitor", "LARP_MONITOR", &["", "2", "3", "4"]),
    ("window_place", "LARP_WINDOW_PLACE", &["", "0"]),
    ("hdr_refresh", "LARP_HDR_REFRESH", &["", "1"]),
    ("reshade", "LARP_RESHADE", &["", "1"]),
    ("rain_sky", "LARP_WEATHER_RAIN_SKY", &["", "1", "36"]),
    ("rain_linear", "LARP_WEATHER_RAIN_LINEAR", &["", "1"]),
    ("exit_game", "LARP_EXIT_GAME", &["", "0"]),
    (
        "gpu_awake_light",
        "LARP_GPU_AWAKE_LIGHT",
        &["", "1", "count"],
    ),
    ("audio_mmcss", "LARP_AUDIO_MMCSS", &["", "1"]),
    (
        "menu_keys",
        "LARP_MENU_KEYS",
        &["", "F10,F1", "F11,F10", "F1,F11"],
    ),
    ("overlay_key", "LARP_OVERLAY_KEY", &["", "F11", "F2", "F3"]),
    ("frame_warp_own", "LARP_FRAME_WARP_OWN", &["", "1", "0"]),
    ("fg_reset_guard", "LARP_FG_RESET_GUARD", &["", "1"]),
    (
        "frame_waitable_timer",
        "LARP_FRAME_WAITABLE_TIMER",
        &["", "1"],
    ),
    ("mouse_reclaim", "LARP_MOUSE_RECLAIM", &["", "0"]),
    ("ime_detach", "LARP_IME_DETACH", &["", "0"]),
    ("pad_taps", "LARP_PAD_TAPS", &["", "0"]),
    (
        "kept_mib",
        "LARP_PC_RENDER_KEPT_MIB",
        &["", "auto", "1024", "2048", "4096"],
    ),
    (
        "kept_seconds",
        "LARP_PC_RENDER_KEPT_SECONDS",
        &["", "60", "600"],
    ),
    (
        "stream_speed_rule",
        "LARP_STREAM_SPEED_RULE",
        &["", "soft", "off"],
    ),
    ("hair_shadow_fix", "LARP_HAIR_SHADOW_FIX", &["", "1"]),
    ("d16_bias", "LARP_D16_BIAS", &["", "0"]),
    ("frame_batch_guard", "LARP_FRAME_BATCH_GUARD", &["", "0"]),
    ("node_lock_pair", "LARP_NODE_LOCK_PAIR", &["", "0"]),
    ("node_wait_s", "LARP_NODE_WAIT_S", &["", "30", "60", "0"]),
    ("stall_s", "LARP_STALL_S", &["", "60", "0"]),
    (
        "stall_removed_check",
        "LARP_STALL_REMOVED_CHECK",
        &["", "0"],
    ),
    ("pool_full_guard", "LARP_POOL_FULL_GUARD", &["", "0"]),
    ("entry_type_guard", "LARP_ENTRY_TYPE_GUARD", &["", "0"]),
    ("scene_queue_room", "LARP_SCENE_QUEUE_ROOM", &["", "0"]),
    ("title_watchdog", "LARP_TITLE_WATCHDOG", &["", "0"]),
    ("title_guards", "LARP_TITLE_GUARDS", &["", "1"]),
    (
        "view_finish_guard",
        "LARP_VIEW_FINISH_GUARD",
        &["", "1", "report"],
    ),
    ("water_full_record", "LARP_WATER_FULL_RECORD", &["", "0"]),
    ("jobpool_log", "LARP_JOBPOOL_LOG", &["", "0"]),
    ("jobpool_scale", "LARP_JOBPOOL_SCALE", &["", "2", "3", "4"]),
    ("load_hand_over", "LARP_LOAD_HAND_OVER", &["", "1"]),
    ("load_poll_us", "LARP_LOAD_POLL_US", &["", "800", "500"]),
    ("audio_pacer_hires", "LARP_AUDIO_PACER_HIRES", &["", "1"]),
    (
        "dstorage_memprio",
        "LARP_DSTORAGE_MEMPRIO",
        &["", "low", "verylow"],
    ),
    ("dstorage_shield", "LARP_DSTORAGE_SHIELD", &["", "1"]),
    (
        "d3d12_bg_mode",
        "LARP_D3D12_BG_MODE",
        &["", "default", "allowed", "no-profiling", "no-work"],
    ),
    (
        "driver_cache_trim",
        "LARP_DRIVER_CACHE_TRIM",
        &["", "1", "0"],
    ),
    ("frame_times", "LARP_FRAME_TIMES", &["", "1"]),
    (
        "rain_linear_exp",
        "LARP_WEATHER_RAIN_LINEAR_EXP",
        &["", "0.25", "0.75"],
    ),
    (
        "ray_regen_split",
        "LARP_FSR_RAY_REGEN_SPLIT",
        &["", "albedo", "specular"],
    ),
    (
        "ray_regen_stability",
        "LARP_FSR_RAY_REGEN_STABILITY",
        &["", "0", "0.25", "0.75", "1"],
    ),
    (
        "ray_regen_max_radiance",
        "LARP_FSR_RAY_REGEN_MAX_RADIANCE",
        &["", "0", "50", "200", "1000"],
    ),
    (
        "ray_regen_diffuse_hit",
        "LARP_FSR_RAY_REGEN_DIFFUSE_HIT",
        &["", "5", "20", "50"],
    ),
    (
        "ray_regen_bypass",
        "LARP_FSR_RAY_REGEN_BYPASS",
        &["", "0", "2", "4"],
    ),
    (
        "ray_regen_validation",
        "LARP_FSR_RAY_REGEN_VALIDATION",
        &["", "1"],
    ),
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fsutil::test_dir;

    #[test]
    fn the_program_is_found_by_its_name() {
        let dir = test_dir("native-program");
        let layout = Layout::at(&dir);
        let s = Settings::default();
        // Nothing there yet: csr's name.
        assert_eq!(program(&s, &layout), layout.bin().join("csr.exe"));
        std::fs::create_dir_all(layout.bin()).unwrap();
        std::fs::write(layout.bin().join("csr.exe"), b"x").unwrap();
        std::fs::write(layout.bin().join("csr_native.dll"), b"x").unwrap();
        let p = program(&s, &layout);
        assert_eq!(p, layout.bin().join("csr.exe"));
        assert_eq!(library(&p), Some(layout.bin().join("csr_native.dll")));
        assert_eq!(identity_files(&p, CpuTier::Avx2).len(), 2, "no pack yet");
        std::fs::write(layout.bin().join(PACK), b"x").unwrap();
        assert_eq!(identity_files(&p, CpuTier::Avx2).len(), 3);
        // CPU tier builds of the library: the fastest this processor runs.
        assert_eq!(tier_library(&p, CpuTier::Avx512), None);
        for t in ["baseline", "avx2"] {
            let d = layout.bin().join("cpu").join(t);
            std::fs::create_dir_all(&d).unwrap();
            std::fs::write(d.join("csr_native.dll"), t).unwrap();
        }
        let avx2 = layout.bin().join("cpu").join("avx2").join("csr_native.dll");
        assert_eq!(
            tier_library(&p, CpuTier::Avx512),
            Some((avx2.clone(), CpuTier::Avx2))
        );
        assert_eq!(
            tier_library(&p, CpuTier::Baseline).map(|t| t.1),
            Some(CpuTier::Baseline)
        );
        assert!(identity_files(&p, CpuTier::Avx2).contains(&avx2));
        assert_eq!(library_target(&p), layout.bin().join("csr_native.dll"));
        assert_eq!(
            library_target(&layout.bin().join("elsewhere").join("csr.exe")),
            layout.bin().join("elsewhere").join("csr_native.dll"),
            "its name when none is there"
        );
        assert_eq!(starter(&p), layout.bin().join(STARTER));
        // A chosen file wins.
        let chosen = Settings {
            native_engine: "elsewhere\\csr.exe".into(),
            ..s
        };
        assert_eq!(
            program(&chosen, &layout),
            layout.resolve("elsewhere\\csr.exe")
        );
    }

    #[test]
    fn a_build_folder_is_checked_by_its_files() {
        let dir = test_dir("native-build-folder");
        let bin = dir.join("bin");
        std::fs::create_dir_all(bin.join("D3D12")).unwrap();
        // Nothing yet: everything play needs is missing.
        let c = check_build(&dir);
        assert_eq!(c.bin, bin);
        assert!(!c.ok());
        assert_eq!(
            c.missing(),
            ["csr.exe", "csr_native.dll", PACK, "D3D12\\D3D12Core.dll"]
        );
        for f in ["csr.exe", "csr_native.dll", "D3D12\\D3D12Core.dll"] {
            std::fs::write(bin.join(f), b"x").unwrap();
        }
        // No pack and no starter to make one.
        assert_eq!(check_build(&dir).missing(), [PACK]);
        std::fs::write(bin.join(STARTER), b"x").unwrap();
        let c = check_build(&dir);
        assert!(c.ok() && c.can_make_pack, "the pack can be made on this PC");
        assert_eq!(c.program(), bin.join("csr.exe"));
        assert!(!c.has("xess\\libxess_fg.dll"));
        // The bin folder itself is taken too.
        assert_eq!(check_build(&bin).bin, bin);
        // FSR: the program's own fsr folder is found and not named to it.
        let program = bin.join("csr.exe");
        assert_eq!(fsr_dir(&program), None);
        std::fs::create_dir_all(bin.join("fsr")).unwrap();
        std::fs::write(bin.join("fsr").join("amd_fidelityfx_loader_dx12.dll"), b"x").unwrap();
        assert_eq!(fsr_dir(&program), Some(bin.join("fsr")));
        assert!(check_build(&dir).has("fsr\\amd_fidelityfx_loader_dx12.dll"));
        // The runtime keys prepared pipelines.
        assert!(identity_files(&program, CpuTier::Avx2).contains(&d3d12_core(&program)));
    }

    #[test]
    fn no_variable_fixes_a_menu_row() {
        let dir = test_dir("native-no-row-vars");
        let layout = Layout::at(&dir);
        let mut s = Settings {
            profile_on: true,
            skip_intro: true,
            ..Default::default()
        };
        crate::config::profile::set(&mut s.profile, "HUSTLER_UPSCALER", Some("xess"));
        crate::config::profile::set(&mut s.profile, "HUSTLER_FRAME_GENERATION", Some("2x"));
        crate::config::profile::set(&mut s.profile, "HUSTLER_FRAME_GENERATOR", Some("xess"));
        crate::config::profile::set(&mut s.profile, "LARP_SHIFT_SPRINT_TOGGLE", Some("1"));
        let program = layout.bin().join("csr.exe");
        let log = layout.logs().join("play.log");
        let vars = base_vars(&s, &layout, &program, &log, false, false);
        let has = |k: &str| vars.iter().any(|(n, _)| n == k);
        for fixed in [
            "HUSTLER_UPSCALER",
            "HUSTLER_FRAME_GENERATION",
            "HUSTLER_FRAME_GENERATOR",
            "HUSTLER_DISPLAY_MODE",
            "HUSTLER_SKIP_INTRO",
            "LARP_FSR_PATH",
        ] {
            assert!(!has(fixed), "{fixed}");
        }
        for k in [
            "HUSTLER_DATA_DIR",
            "HUSTLER_D3D12_DRED",
            "LARP_NO_PLAY_NOW",
            "LARP_SHIFT_SPRINT_TOGGLE",
        ] {
            assert!(has(k), "{k}");
        }
        // A safe start turns frame generation off for that start.
        let safe = base_vars(&s, &layout, &program, &log, false, true);
        assert!(
            safe.iter()
                .any(|(k, v)| k == "HUSTLER_FRAME_GENERATION" && v == "off")
        );
    }

    #[test]
    fn rows_are_written_into_the_programs_files_and_read_back() {
        let dir = test_dir("native-rows");
        std::fs::write(
            dir.join(SETTINGS_FILE),
            "; header\r\n[picture]\r\n; Upscaler.\r\nupscaler = fsr\r\nframe_generation = off\r\nskip_intro = default\r\n",
        )
        .unwrap();
        std::fs::write(dir.join(MENU_FILE), "picture_preset = veryhigh\r\n").unwrap();
        let mut s = Settings {
            profile_on: true,
            ..Default::default()
        };
        crate::config::profile::set(&mut s.profile, "HUSTLER_UPSCALER", Some("xess"));
        crate::config::profile::set(&mut s.profile, "HUSTLER_FRAME_GENERATION", Some("2x"));
        crate::config::profile::set(&mut s.profile, "HUSTLER_NO_VIGNETTE", Some("1"));
        let doc = IniDoc::load(&dir.join(SETTINGS_FILE)).unwrap();
        let rows = start_rows(&s, false, &doc, &IniDoc::default());
        assert!(write_rows(&dir, &rows).unwrap());
        let text = std::fs::read_to_string(dir.join(SETTINGS_FILE)).unwrap();
        assert!(
            text.contains("; Upscaler.\r\nupscaler = xess\r\n"),
            "{text}"
        );
        assert!(text.contains("frame_generation = 2x") && text.contains("skip_intro = on"));
        assert!(text.contains("vignette = off"), "{text}");
        crate::config::profile::set(&mut s.profile, "HUSTLER_ANISO", Some("16"));
        let rows = start_rows(
            &s,
            false,
            &IniDoc::load(&dir.join(SETTINGS_FILE)).unwrap(),
            &IniDoc::default(),
        );
        assert!(write_rows(&dir, &rows).unwrap());
        let menu = IniDoc::load(&dir.join(MENU_FILE)).unwrap();
        assert_eq!(menu.get("aniso"), Some("16"));
        assert_eq!(menu.get("picture_preset"), Some("veryhigh"));
        assert!(!write_rows(&dir, &rows).unwrap(), "nothing new");
        // The game turned frame generation off: the profile follows.
        crate::engine::ini::apply(
            &dir.join(SETTINGS_FILE),
            &[("picture", "frame_generation", "off")],
        )
        .unwrap();
        assert!(sync_profile(&mut s, &dir));
        assert!(!crate::config::profile::generates_frames(&s.profile));
        // The intro is left alone once the file says anything.
        let doc = IniDoc::parse("[picture]\nskip_intro = off\n");
        assert!(
            start_rows(&s, false, &doc, &IniDoc::default())
                .iter()
                .all(|r| r.2 != "skip_intro")
        );
    }

    #[test]
    fn every_switch_a_start_sets_is_the_programs() {
        let dir = test_dir("native-engine-names");
        let layout = Layout::at(&dir);
        let mut s = Settings {
            profile_on: true,
            ..Default::default()
        };
        s.set_option("anisotropy16", true);
        crate::config::profile::set(&mut s.profile, "HUSTLER_SDL_PATH", Some("C:\\sdl"));
        for mode in [
            crate::engine::env::Mode::Play,
            crate::engine::env::Mode::SafePlay,
            crate::engine::env::Mode::PrepareShaders,
        ] {
            let env =
                crate::engine::env::env_vars(&s, &layout, mode, &layout.bin().join("csr.exe"));
            for (k, _) in &env {
                assert!(
                    k.starts_with(ENGINE_PREFIX)
                        || k.starts_with("LARP_")
                        || k.starts_with("CSR_")
                        || k.starts_with("SDL_"),
                    "{k}"
                );
            }
            assert!(
                env.iter().any(|(k, _)| k == COMPILE)
                    == (mode == crate::engine::env::Mode::PrepareShaders)
            );
        }
        for p in [ENGINE_PREFIX, "LARP_", "CSR_"] {
            assert!(CLEARED_PREFIXES.contains(&p), "{p}");
        }
    }

    #[test]
    fn sixteen_x_filtering_is_the_menus_aniso_row() {
        let dir = test_dir("native-option-rows");
        let layout = Layout::at(&dir);
        let mut s = Settings {
            skip_intro: false,
            ..Default::default()
        };
        s.set_option("anisotropy16", true);
        let none = IniDoc::default();
        // On: the row, never the variable that would fix it (the others' switch stays).
        let rows = start_rows(&s, false, &none, &none);
        assert!(rows.contains(&(RowFile::Menu, "", "aniso", "16".to_string())));
        let program = layout.bin().join("csr.exe");
        let vars =
            crate::engine::env::env_vars(&s, &layout, crate::engine::env::Mode::Play, &program);
        assert!(vars.iter().all(|(k, _)| k != "HUSTLER_ANISO"));
        assert!(
            vars.iter()
                .any(|(k, v)| k == "HUSTLER_ANISO_ALL" && v == "1")
        );
        assert!(write_rows(&dir, &rows).unwrap());
        assert_eq!(
            IniDoc::load(&dir.join(MENU_FILE)).unwrap().get("aniso"),
            Some("16")
        );
        // Turned off here: the program's own filter comes back at the next start.
        s.set_option("anisotropy16", false);
        let menu = IniDoc::load(&dir.join(MENU_FILE)).unwrap();
        let rows = start_rows(&s, false, &none, &menu);
        assert_eq!(rows, [(RowFile::Menu, "", "aniso", "0".to_string())]);
        // Off with another filter in the file (the game's or the profile's): left as it is.
        assert!(start_rows(&s, false, &none, &IniDoc::parse("aniso = 8\n")).is_empty());
        // A profile field of the same row wins (written after).
        s.set_option("anisotropy16", true);
        s.profile_on = true;
        crate::config::profile::set(&mut s.profile, "HUSTLER_ANISO", Some("8"));
        let rows = start_rows(&s, false, &none, &none);
        let last = rows.iter().rev().find(|r| r.2 == "aniso").unwrap();
        assert_eq!(last.3, "8");
        // After a session the option follows the row.
        std::fs::write(dir.join(MENU_FILE), "aniso = 4\n").unwrap();
        assert!(sync_options(&mut s, &dir, false));
        assert!(!s.is_on("anisotropy16"));
        std::fs::write(dir.join(MENU_FILE), "aniso = 16\n").unwrap();
        assert!(sync_options(&mut s, &dir, false) && s.is_on("anisotropy16"));
        assert!(!sync_options(&mut s, &dir, false));
    }

    #[test]
    fn menu_row_options_are_written_as_their_rows_never_as_variables() {
        let dir = test_dir("native-more-option-rows");
        let layout = Layout::at(&dir);
        let mut s = Settings {
            skip_intro: false,
            ..Default::default()
        };
        s.set_choice("gas_ramp", Some("300"));
        s.set_option("optiscaler", true);
        s.set_option("no_rebar", true);
        s.set_option("weather_fix", true);
        s.set_option("reshade", true);
        s.set_option("open_as_set", true);
        s.set_option("tree_fix_off", true);
        s.set_choice("rt_ultra", Some("max"));
        s.set_choice("menu_keys", Some("f10_f1"));
        let none = IniDoc::default();
        let rows = start_rows(&s, false, &none, &none);
        for want in [
            (RowFile::Menu, "", "gas_ramp", "300"),
            (RowFile::Menu, "", "rebar", "0"),
            (RowFile::Menu, "", "reshade", "1"),
            (RowFile::Menu, "", "window_place", "0"),
            (RowFile::Menu, "", "tree_fix", "0"),
            (RowFile::Menu, "", "rt_ultra", "max"),
            (RowFile::Menu, "", "menu_keys", "F10,F1"),
            (RowFile::Settings, "picture", "optiscaler", "on"),
            (RowFile::Settings, "picture", "weather_fix", "on"),
        ] {
            assert!(
                rows.contains(&(want.0, want.1, want.2, want.3.to_string())),
                "{want:?} in {rows:?}"
            );
        }
        let program = layout.bin().join("csr.exe");
        let vars =
            crate::engine::env::env_vars(&s, &layout, crate::engine::env::Mode::Play, &program);
        for held in [
            "LARP_GAS_RAMP",
            "LARP_OPTISCALER",
            "HUSTLER_GPU_UPLOAD",
            "LARP_NO_REBAR",
            "HUSTLER_WEATHER_FIX",
            "LARP_RESHADE",
            "LARP_WINDOW_PLACE",
            "LARP_TREE_FIX",
            "LARP_RT_ULTRA",
            "LARP_MENU_KEYS",
        ] {
            assert!(vars.iter().all(|(k, _)| k != held), "{held}");
        }
        assert!(write_rows(&dir, &rows).unwrap());
        // Turned off here: the switch's own default (the row's empty value).
        let mut off = s.clone();
        off.set_option("tree_fix_off", false);
        off.set_choice("rt_ultra", None);
        let read = |f| IniDoc::load(&row_file(&dir, f)).unwrap();
        let back = start_rows(&off, false, &read(RowFile::Settings), &read(RowFile::Menu));
        for key in ["tree_fix", "rt_ultra"] {
            assert!(
                back.contains(&(RowFile::Menu, "", key, String::new())),
                "{key} in {back:?}"
            );
        }
        // Turned off here: the program's own words come back.
        s.set_choice("gas_ramp", None);
        s.set_option("optiscaler", false);
        let read = |f| IniDoc::load(&row_file(&dir, f)).unwrap();
        let rows = start_rows(&s, false, &read(RowFile::Settings), &read(RowFile::Menu));
        assert!(rows.contains(&(RowFile::Menu, "", "gas_ramp", "0".to_string())));
        assert!(rows.contains(&(
            RowFile::Settings,
            "picture",
            "optiscaler",
            "off".to_string()
        )));
        assert_eq!(
            option_choice_row("gas_ramp", Some("150")),
            Some((RowFile::Menu, "", "gas_ramp", "150".to_string()))
        );
        assert_eq!(option_choice_row("gas_ramp", Some("7")), None);
        // After a session the options follow what F1 and F10 say.
        std::fs::write(dir.join(MENU_FILE), "gas_ramp = 800\nrebar = 1\n").unwrap();
        std::fs::write(dir.join(SETTINGS_FILE), "[picture]\noptiscaler = on\n").unwrap();
        assert!(sync_options(&mut s, &dir, false));
        assert_eq!(s.choice_of("gas_ramp"), Some("800"));
        assert!(s.is_on("optiscaler") && !s.is_on("no_rebar"));
        assert!(!sync_options(&mut s, &dir, false));
        std::fs::write(dir.join(MENU_FILE), "gas_ramp = 0\n").unwrap();
        assert!(sync_options(&mut s, &dir, false) && !s.is_on("gas_ramp"));
        // An engine switch's start row: F1's value is the option's, its
        // empty default is the option off.
        std::fs::write(
            dir.join(MENU_FILE),
            "tree_fix = 0\nrt_ultra = raw\nreshade = \n",
        )
        .unwrap();
        assert!(sync_options(&mut s, &dir, false));
        assert!(s.is_on("tree_fix_off") && !s.is_on("reshade"));
        assert_eq!(s.choice_of("rt_ultra"), Some("raw"));
        std::fs::write(dir.join(MENU_FILE), "tree_fix = \nrt_ultra = \n").unwrap();
        assert!(sync_options(&mut s, &dir, false));
        assert!(!s.is_on("tree_fix_off") && !s.is_on("rt_ultra"));
    }

    /// Every launcher option for a switch that has an F1 start row
    /// ([`F1_START_ROWS`]) is that row, never the variable (which would fix
    /// the row in F1 and F10): its words are the row's own, off is the row's
    /// default, and it shows "In F1 too". The frame times row's switch is
    /// set by the launcher itself (its own frame-time file), never an option.
    #[test]
    fn every_switch_with_an_f1_start_row_is_written_as_that_row() {
        use crate::config::options::OPTIONS;
        let mut rows = 0;
        for &(key, switch, values) in F1_START_ROWS {
            for o in OPTIONS {
                assert!(
                    o.vars.iter().all(|(k, _)| *k != switch),
                    "{}: {switch}",
                    o.id
                );
            }
            let of: Vec<_> = OPTION_ROWS.iter().filter(|r| r.key == key).collect();
            if switch == FRAME_TIMES {
                assert!(of.is_empty(), "{key}");
                continue;
            }
            assert_eq!(of.len(), 1, "{key}: one option");
            let r = of[0];
            assert_eq!(r.file, RowFile::Menu, "{key}");
            assert_eq!(r.off, values[0], "{key}: off is the row's default");
            let o = crate::config::options::find(r.option).unwrap();
            let words: Vec<&str> = if o.choices.is_empty() {
                vec![r.on]
            } else {
                o.choices.iter().map(|(_, v)| *v).collect()
            };
            for w in words {
                assert!(
                    w != values[0] && values.contains(&w),
                    "{key} = {w}: a value of the row's, not its default"
                );
            }
            rows += 1;
        }
        assert_eq!(rows, 67);
    }

    /// A safe start leaves the options beyond safe tuning out, rows too, and
    /// the session after it does not turn them off: the next start has them.
    #[test]
    fn a_safe_start_leaves_the_risky_rows_out() {
        let dir = test_dir("native-safe-option-rows");
        let mut s = Settings::default();
        s.set_option("fg_reset_guard", true);
        s.set_option("title_watchdog_off", true);
        s.set_option("audio_mmcss", true);
        let none = IniDoc::default();
        let rows = start_rows(&s, false, &none, &none);
        for (key, word) in [
            ("fg_reset_guard", "1"),
            ("title_watchdog", "0"),
            ("audio_mmcss", "1"),
        ] {
            assert!(
                rows.contains(&(RowFile::Menu, "", key, word.to_string())),
                "{key}"
            );
        }
        let held = IniDoc::parse("fg_reset_guard = 1\ntitle_watchdog = 0\naudio_mmcss = 1\n");
        let safe = start_rows(&s, true, &none, &held);
        for (key, word) in [
            ("fg_reset_guard", ""),
            ("title_watchdog", ""),
            ("audio_mmcss", "1"),
        ] {
            assert!(
                safe.contains(&(RowFile::Menu, "", key, word.to_string())),
                "{key} in {safe:?}"
            );
        }
        assert!(write_rows(&dir, &safe).unwrap());
        assert!(!sync_options(&mut s, &dir, true));
        assert!(
            s.is_on("fg_reset_guard") && s.is_on("title_watchdog_off") && s.is_on("audio_mmcss")
        );
        assert!(sync_options(&mut s, &dir, false) && !s.is_on("fg_reset_guard"));
    }

    /// Every row the launcher writes is spelled as the native program reads
    /// it. The menu file's rows and words, as its F1 menu has them
    /// (`panels/f1/extra.rs` STARTS, `Store::Menu`, and not a setting of the
    /// program: `panels/f1/base/ours.rs`; read at the start by
    /// `panels/f1/base/begin.rs`); the settings file's are
    /// `graphics::NATIVE_SETTINGS` (the native program's settings table).
    #[test]
    fn every_row_is_spelled_as_the_native_program_reads_it() {
        const MENU_ROWS: &[(&str, &[&str])] = &[
            ("aniso", &["0", "16", "8", "4", "2"]),
            (
                "hdr_paper_white",
                &["150", "80", "100", "200", "250", "300", "400", "500"],
            ),
            (
                "hdr_max_nits",
                &["auto", "400", "600", "800", "1000", "1500", "2000", "4000"],
            ),
            (
                "card_budget",
                &["", "4096", "6144", "8192", "10240", "12288"],
            ),
            (
                "stream_budget",
                &["", "2000", "2200", "2500", "3000", "4000", "5000", "6000"],
            ),
            ("ram_trim", &["driver-cache", "soft", "whole", "off"]),
            ("rebar", &["1", "0"]),
            ("flight_mouse", &["0", "1"]),
            ("map_wheel_invert", &["0", "1"]),
            ("wheel_radial_panels", &["0", "1"]),
            ("gas_ramp", &["0", "300", "150", "500", "800", "1200"]),
            ("smooth_steering", &["0", "120", "60", "200", "300"]),
            (
                "ads_sensitivity",
                &[
                    "1", "0.5", "0.6", "0.7", "0.8", "0.9", "1.1", "1.25", "1.5", "2",
                ],
            ),
            (
                "stick_drag_range",
                &["0", "200", "400", "800", "1600", "3200"],
            ),
        ];
        // The F10 rows of `settings.ini` an option writes that the Graphics
        // page does not show (the option is their one control here), as the
        // native program's settings table has them (`csr-game` `settings.rs`).
        const OPTION_SETTINGS_ROWS: &[(&str, &[&str])] = &[
            ("weather_fix", &["default", "off", "on"]),
            ("fsr_ray_regen", &["default", "off", "on"]),
            ("full_reflections", &["default", "off", "on"]),
            ("optiscaler", &["default", "off", "on"]),
        ];
        assert_eq!(
            (SETTINGS_FILE, MENU_FILE),
            ("settings.ini", "menu_style.ini")
        );
        let check = |file: RowFile, section: &str, key: &str, word: &str| match file {
            RowFile::Menu => {
                assert_eq!(section, "", "{key}: the menu's file has no sections");
                let words = MENU_ROWS
                    .iter()
                    .find(|(k, _)| *k == key)
                    .map(|(_, w)| *w)
                    .or_else(|| {
                        F1_START_ROWS
                            .iter()
                            .find(|(k, ..)| *k == key)
                            .map(|(.., w)| *w)
                    })
                    .unwrap_or_else(|| panic!("{key}: no row of the menu's file"));
                assert!(words.contains(&word), "{key} = {word}");
            }
            RowFile::Settings => {
                if let Some((_, words)) = OPTION_SETTINGS_ROWS.iter().find(|(k, _)| *k == key) {
                    assert_eq!(section, "picture", "{key}");
                    assert!(words.contains(&word), "{key} = {word}");
                    assert!(
                        crate::config::graphics::find(key).is_none(),
                        "{key}: two controls"
                    );
                    return;
                }
                let row = crate::config::graphics::find(key)
                    .unwrap_or_else(|| panic!("{key}: no row of the settings file"));
                assert_eq!(row.section, section, "{key}");
                assert!(row.values.contains(&word), "{key} = {word}");
            }
        };
        for f in crate::config::profile::FIELDS {
            let Some(row) = f.row else { continue };
            for v in f.choices() {
                if let Some(w) = f.row_word(&v) {
                    check(row.file, row.section, row.key, &w);
                }
            }
            if let crate::config::profile::RowValue::Flag(w) = row.value {
                check(row.file, row.section, row.key, w);
            }
        }
        for r in OPTION_ROWS {
            let o = crate::config::options::find(r.option).expect(r.option);
            if o.choices.is_empty() {
                check(r.file, r.section, r.key, r.on);
            } else {
                assert!(
                    r.on.is_empty(),
                    "{}: a choice row writes its choices",
                    r.option
                );
                for (_, v) in o.choices {
                    check(r.file, r.section, r.key, v);
                }
            }
            check(r.file, r.section, r.key, r.off);
            // A row is never also a variable of the option (it would hold the row).
            assert!(
                o.vars.is_empty() || r.option == "anisotropy16",
                "{}",
                r.option
            );
        }
    }

    #[test]
    fn the_own_home_is_only_for_data_kept_there() {
        let mut s = Settings::default();
        assert_eq!(home_for(&s), own_home());
        s.native_data = crate::config::DataHome::Launcher;
        assert_eq!(home_for(&s), None);
    }

    #[test]
    fn the_starters_status_and_progress_are_read() {
        let ready = "card=Some Card (1002:73df, 12272 MiB)\nkind=amd-64\nbuild=ab12\nprogram=present\npack=ready\nready=yes\n";
        let s = status_of(ready).unwrap();
        assert_eq!(s.kind, "amd-64");
        assert_eq!(s.card, "Some Card (1002:73df, 12272 MiB)");
        assert!(s.program && s.ready && s.pack == PackState::Ready);
        let other =
            "card=X\nkind=nvidia-32\nprogram=missing\npack=other (ab amd-64 4 10)\nready=no\n";
        let s = status_of(other).unwrap();
        assert!(!s.program && !s.ready && s.pack == PackState::Other);
        assert_eq!(status_of("csr-starter: --game wants a value"), None);
        assert_eq!(pack_progress_of("pack 120/900"), Some((120, 900)));
        assert_eq!(pack_progress_of("pack render.pack is ready"), None);
        assert_eq!(pack_progress_of("program made"), None);
    }

    #[test]
    fn csr_packs_card_kind_is_this_cards() {
        let rx6700 = "AMD Radeon RX 6700 XT (1002:73df, 12272 MiB)";
        assert_eq!(pack_card("amd-64", rx6700).as_deref(), Some("amd-64-rdna2"));
        assert_eq!(pack_card("amd-32", rx6700).as_deref(), Some("amd-32-rdna2"));
        assert_eq!(
            pack_card("amd-64", "AMD Radeon RX 7900 XTX (1002:744c, 24560 MiB)").as_deref(),
            Some("amd-64-rdna3")
        );
        assert_eq!(
            pack_card("amd-64", "AMD Radeon RX 9070 XT (1002:7550, 16304 MiB)").as_deref(),
            Some("amd-64-rdna4")
        );
        // An id it does not know: by the name.
        assert_eq!(
            pack_card("amd-64", "AMD Radeon RX 7600 (1002:ffff, 8000 MiB)").as_deref(),
            Some("amd-64-rdna3")
        );
        assert_eq!(
            pack_card(
                "nvidia-32",
                "NVIDIA GeForce RTX 4070 (10de:2786, 12000 MiB)"
            )
            .as_deref(),
            Some("nvidia-32")
        );
        // RX 5000 and others: not supported.
        assert_eq!(
            pack_card("amd-64", "AMD Radeon RX 5700 XT (1002:731f, 8176 MiB)"),
            None
        );
        assert_eq!(
            pack_card("intel-32", "Intel Arc (8086:56a0, 8000 MiB)"),
            None
        );
        assert_eq!(
            pack_card_asked(" AMD-64-RDNA3 ").as_deref(),
            Some("amd-64-rdna3")
        );
        assert_eq!(pack_card_asked("amd-64"), None);
        assert_eq!(pack_card_asked("nvidia-64"), None);
    }

    #[test]
    fn our_pack_is_ready_by_its_key_and_note() {
        let build = "b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93";
        // The note as the starter writes it (D:\csr-test's own).
        let note = pack_note(build, "amd-64", 1545428489);
        assert_eq!(note, format!("{build} amd-64 4 1545428489"));
        assert!(pack_note_fits(&note, build, "amd-64", 1545428489));
        assert!(!pack_note_fits(&note, build, "amd-64", 1));
        assert!(!pack_note_fits(&note, build, "nvidia-32", 1545428489));
        assert!(!pack_note_fits(
            &note,
            &"0".repeat(64),
            "amd-64",
            1545428489
        ));
        let key = "csr-pack 1 amd-64-rdna2 translator 0807a302ff0e5898 switches [] key 87607db76bad192a28746c1eda8f3850";
        let status = |pack| PackStatus {
            card: "AMD Radeon RX 6700 XT (1002:73df, 12272 MiB)".into(),
            kind: "amd-64".into(),
            program: true,
            pack,
            ready: false,
            build: build.into(),
            ours: None,
        };
        let ours = |file_key: Option<&str>, note: Option<&str>| OurPack {
            card: "amd-64-rdna2".into(),
            key: key.into(),
            file_key: file_key.map(str::to_string),
            note: note.map(str::to_string),
        };
        let s = with_ours(
            status(PackState::Ready),
            ours(Some(key), Some(&note)),
            1545428489,
        );
        assert!(s.ready && s.pack == PackState::Ready);
        assert_eq!(OurPack::short(key), "87607db76bad192a28746c1eda8f3850");
        // Another translator or card: stale, though the starter says ready.
        let other = key.replace("87607db7", "00000000");
        let s = with_ours(
            status(PackState::Ready),
            ours(Some(&other), Some(&note)),
            1545428489,
        );
        assert!(!s.ready && s.pack == PackState::Other);
        // No key file (the engine's own maker made it): stale for ours.
        let s = with_ours(
            status(PackState::Ready),
            ours(None, Some(&note)),
            1545428489,
        );
        assert_eq!(s.pack, PackState::Other);
        // Another game build.
        let s = with_ours(
            status(PackState::Other),
            ours(Some(key), Some("x amd-64 4 1545428489")),
            1545428489,
        );
        assert_eq!(s.pack, PackState::Other);
        // No note: put there by hand, the key decides.
        let s = with_ours(status(PackState::ByHand), ours(Some(key), None), 1545428489);
        assert!(s.ready && s.pack == PackState::ByHand);
        // No pack, or no PC program.
        let s = with_ours(status(PackState::Missing), ours(Some(key), Some(&note)), 0);
        assert!(!s.ready && s.pack == PackState::Missing);
        let mut no_program = status(PackState::Ready);
        no_program.program = false;
        assert!(!with_ours(no_program, ours(Some(key), Some(&note)), 1545428489).ready);
        // The starter's build= line is read.
        let st =
            status_of("card=X\nkind=amd-64\nbuild=ab12\nprogram=present\npack=ready\nready=yes\n")
                .unwrap();
        assert_eq!(st.build, "ab12");
    }

    #[test]
    fn csr_packs_progress_and_what_was_there_are_read() {
        assert_eq!(
            packer_progress_of("4500 of 45000, 61 s"),
            Some((4500, 45000))
        );
        assert_eq!(packer_progress_of("12 not made"), None);
        assert_eq!(
            packer_progress_of("45000 containers in 2400 s: quad 1"),
            None
        );
        let line = "PC renderer: compiling before play: 5 of 400 compiled in 0.2 minutes, 1 % of the work (10 ms expected, 9 on 10 threads), 69600 of 70000 were there, 2 cannot be; kept";
        assert_eq!(there_of(line), Some((69600, 70000, 2)));
        assert_eq!(there_of("nothing here"), None);
    }

    #[test]
    fn progress_gates_and_receipts_are_read_from_the_words_the_program_writes() {
        let p = "2026-12-24T10:00:00Z  INFO csr_pc::render::prepare: PC renderer: compiling before play: 120 of 900 compiled in 1.2 minutes, 14 % of the work (9000 ms expected, 8000 on 10 threads), 30 of 1000 were there, 0 cannot be; kept";
        assert_eq!(progress_of(p), Some((120, 900, 14.0)));
        assert_eq!(
            progress_of("PC renderer: everything is compiled before play"),
            None
        );
        let g = "INFO csr_pc::render::gates: runtime gates over 300 frames: G1 3, G2 0, G3 0, G4 6283 (since the start G1 27, G2 39, G3 0, G4 60,000); G1 draws and dispatches left out 3";
        assert_eq!(
            gates_of(g),
            Some(([3, 0, 0, 6283], [27, 39, 0, 60000], 300))
        );
        let f = "INFO csr_pc::render::fgskip: FGASSOC_SUMMARY presents=10 with_inputs=7 generated=6 not_generated=1 no_pass=2 submitted_after_present=1 overwritten=0 recorded=7 submitted=7 main=7 other_queue=0; shown: real=10 shown_generated=9 dropped_generated=1 no_receipt=0";
        assert_eq!(
            receipts_of(f),
            Some(Receipts {
                presents: 10,
                real: 10,
                generated: 9,
                dropped: 1,
                no_receipt: 0
            })
        );
    }
}
