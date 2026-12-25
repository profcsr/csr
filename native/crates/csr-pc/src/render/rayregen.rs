//! AMD FSR Ray Regeneration (the FidelityFX SDK's denoiser) before FSR upscales the engine's picture: the F10 row `fsr_ray_regen`, off by
//! default (it changes the picture), on an AMD Radeon RX 9000 (RDNA 4) only.
//!
//! The runtime is AMD's effect library `amd_fidelityfx_denoiser_dx12.dll` (FidelityFX SDK v2.4.0, `Kits/FidelityFX/signedbin/`, Ray
//! Regeneration 1.2.1; the launcher's Get dependencies fetches it from AMD's release for an RX 9000), which AMD's loader asks for by name like
//! the upscaler. It sits beside the loader in the `fsr` folder; both must carry AMD's Authenticode signature ([`super::rayregen_sign`])
//! before it is loaded ([`preload`], ahead of the loader) or asked for ([`probe`]). Its API is the public one of `ffx_denoiser.h` (MIT): a
//! context of `ffxCreateContextDescDenoiser`, which AMD's runtime refuses on any card it does not run on (nothing here changes that),
//! dispatched with `ffxDispatchDescDenoiser` and one description per signal chained behind it.
//!
//! It is no upscaler and takes no composed picture: it denoises signals divided by their albedo, at the render size. The engine hands FSR one
//! noisy picture, so, as the open DLSS-RR to FSR-RR bridges do (Rselless/ray-regen-bridge, MatheusFerreiraS/OpenNR-OptiScaler, 7ROBE's
//! OptiScaler, GPL-3.0), at the engine's FSR call ([`super::dlss`], [`before_upscale`]):
//!
//! 1. Ray Reconstruction's guides are found and made ([`super::rr`]: albedo, the specular albedo the environment gives, world normal with
//!    roughness, how far mirrored light went), with the camera of the picture;
//! 2. a prepass of ours ([`super::rayregen_pass`]) splits the picture into an indirect diffuse and an indirect specular signal by albedo
//!    and roughness, divides each by its albedo, and writes the denoiser's linear depth, movement with the depth delta and octahedral
//!    normals; what it does not hand over (the engine's transparencies by its reactive mask, the sky) goes around the denoiser;
//! 3. the denoiser runs on the two signals, then a barrier on every unordered access (OpenNR saw AMD's runtime hang without one where an
//!    upscaler followed on the same list);
//! 4. a compose pass multiplies the albedos back and adds what went around;
//! 5. FSR upscales the composed picture in the place of the engine's.
//!
//! All of it is recorded into the list of ours the engine's FSR call is recorded into, where it stands. A picture without what it needs (a
//! menu, a load, no guides or camera) is upscaled from the engine's own; three dispatches in a row that AMD's runtime refuses turn it off until
//! the row is turned off and on. While it runs, the engine's own filters of its traced reflections stand down, as for Ray Reconstruction,
//! and come back when it stops ([`super::rr`] places and turns them, `merged_title::reflections`; `LARP_RR_RAW` as there).
//!
//! `LARP_FSR_RAY_REGEN`: unset or `auto`: the start probes on an RDNA 4 card only and the row decides; `1`/`on`: the row on, and the probe on
//! any AMD card (AMD's runtime still refuses those before the RX 9000); `0`/`off`: the row off, nothing probed or loaded. On another maker's
//! card, and on an RX 6000 or 7000 with `auto`, nothing of this is loaded or probed, and FSR runs exactly as without it.
//!
//! Tuning, all read once: `LARP_FSR_RAY_REGEN_STABILITY` (AMD's stability bias, default 0.5: AMD's 1 takes fog and steam for noise and
//! darkens them, as the bridges found), `LARP_FSR_RAY_REGEN_MAX_RADIANCE` (default 100 when the engine hands an exposure, else AMD's own; 0
//! keeps AMD's), `LARP_FSR_RAY_REGEN_SPLIT` (`roughness` default, `albedo`, `specular`), `LARP_FSR_RAY_REGEN_DIFFUSE_HIT` (metres, default 10:
//! no diffuse hit distance is known), `LARP_FSR_RAY_REGEN_BYPASS` (the reactive mask's weight for what goes around the denoiser, default 1,
//! 0 none), `LARP_FSR_RAY_REGEN_VALIDATION=1` (AMD's exhaustive validation, slower).
//!
//! From larp picks110 9c0acbbe0a (`rayregen.rs`, ours, GPL-3.0-or-later), written anew for csr's renderer: the guides and camera of csr's
//! Ray Reconstruction, csr's FidelityFX calls ([`super::fsr`]), its passes and barriers. Split, constants and lessons from the bridges
//! named above (GPL-3.0); the API from AMD's `ffx_denoiser.h` and FSR SDK manual (MIT). See NOTICE.md.
use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT;
use windows::core::Interface;

use super::card::Arch;
use super::fsr::{self, Header, Named, alone};
use super::passes::{Is, plain, turn};
use super::rayregen_pass::{self as pass, Basis, Split};
use super::rayregen_sign as sign;
use super::recorder::Renderer;
use super::rr;
use super::textures::Tex;

/// The denoiser's effect library, and AMD's loader, which must be AMD's too.
pub(super) const DLL: &str = "amd_fidelityfx_denoiser_dx12.dll";
const LOADER: &str = "amd_fidelityfx_loader_dx12.dll";

/// `FFX_DENOISER_SIGNAL_INDIRECT_DIFFUSE | FFX_DENOISER_SIGNAL_INDIRECT_SPECULAR`: the two signals the engine's traced light and reflections
/// give.
const SIGNALS: u32 = (1 << 4) | (1 << 5);
/// The render size the probe's context is made for: small, and given back at once.
const PROBE_SIZE: [u32; 2] = [256, 256];
/// `FFX_DENOISER_VERSION` of the header the descriptions follow (1.2.1).
const HEADER_VERSION: u32 = make_version(1, 2, 1);

/// Description kinds (`ffx_denoiser.h`: `FFX_API_MAKE_EFFECT_SUB_ID(0x00050000, sub)`).
const CREATE: u64 = 0x0005_0001;
const CONFIGURE_KEYVALUE: u64 = 0x0005_0021;
const DISPATCH_DENOISER: u64 = 0x0005_0041;
const DISPATCH_INDIRECT_DIFFUSE: u64 = 0x0005_0047;
const DISPATCH_INDIRECT_SPECULAR: u64 = 0x0005_0048;
/// `FfxApiConfigureDenoiserKey`.
const KEY_STABILITY_BIAS: u64 = 2;
const KEY_MAX_RADIANCE: u64 = 3;
/// `FFX_DENOISER_ENABLE_VALIDATION`.
const CREATE_VALIDATION: u32 = 1 << 1;
/// `FfxApiDispatchDenoiserFlags`.
const DISPATCH_RESET: u32 = 1 << 0;
const DISPATCH_NON_ENCODED_ALBEDO: u32 = 1 << 1;

/// The bridges' maximum radiance (AMD's default of 65504 turns fog and light on dark surfaces into a flat glow), in the exposure-normalised
/// units of [`super::rayregen_pass`].
const MAX_RADIANCE: f32 = 100.0;
/// Refused dispatches in a row before it is off for the run (Rselless: 3).
const FAILURES_TO_STOP: u32 = 3;
/// How long what a list on its way may still use is kept after it is let go.
const KEPT: Duration = Duration::from_secs(5);

/// `FFX_DENOISER_MAKE_VERSION`.
const fn make_version(major: u32, minor: u32, patch: u32) -> u32 {
    (major << 22) | (minor << 12) | patch
}

/// `ffxCreateContextDescDenoiser`.
#[repr(C)]
struct CreateDenoiser {
    header: Header,
    version: u32,
    max_render: [u32; 2],
    signal_flags: u32,
    checkerboard_signal_flags: u32,
    flags: u32,
}

/// `ffxConfigureDescDenoiserKeyValue`.
#[repr(C)]
struct ConfigureKeyValue {
    header: Header,
    key: u64,
    count: u64,
    data: *const c_void,
}

/// `FfxApiDenoiserSignal`.
#[repr(C)]
#[derive(Clone, Copy)]
struct Signal {
    input: Named,
    output: Named,
    checkerboard_origin: u32,
}

/// `ffxDispatchDescDenoiserIndirectDiffuse` / `ffxDispatchDescDenoiserIndirectSpecular`.
#[repr(C)]
struct DispatchSignal {
    header: Header,
    signal: Signal,
}

type Matrix = [[f32; 4]; 4];

/// `ffxDispatchDescDenoiser`.
#[repr(C)]
struct DispatchDenoiser {
    header: Header,
    command_list: *mut c_void,
    linear_depth: Named,
    motion_vectors: Named,
    normals: Named,
    specular_albedo: Named,
    diffuse_albedo: Named,
    motion_vector_scale: [f32; 3],
    jitter: [f32; 2],
    camera_position_delta: [f32; 3],
    /// `FfxApiMatrix4x4`: row-major, row vectors.
    view: Matrix,
    projection: Matrix,
    /// `FfxApiFloatBounds`: min, max.
    linear_depth_bounds: [f32; 2],
    render_size: [u32; 2],
    frame_index: u32,
    flags: u32,
}

/// The descriptions' layout as the v2.4.0 headers (`ffx_api.h`, `ffx_api_types.h`, `ffx_denoiser.h`, x64) give it.
const _: () = {
    use std::mem::{offset_of, size_of};
    assert!(size_of::<Named>() == 48);
    assert!(size_of::<CreateDenoiser>() == 40);
    assert!(size_of::<ConfigureKeyValue>() == 40);
    assert!(size_of::<Signal>() == 104);
    assert!(size_of::<DispatchSignal>() == 120);
    assert!(offset_of!(DispatchDenoiser, command_list) == 16);
    assert!(offset_of!(DispatchDenoiser, linear_depth) == 24);
    assert!(offset_of!(DispatchDenoiser, diffuse_albedo) == 216);
    assert!(offset_of!(DispatchDenoiser, motion_vector_scale) == 264);
    assert!(offset_of!(DispatchDenoiser, jitter) == 276);
    assert!(offset_of!(DispatchDenoiser, camera_position_delta) == 284);
    assert!(offset_of!(DispatchDenoiser, view) == 296);
    assert!(offset_of!(DispatchDenoiser, projection) == 360);
    assert!(offset_of!(DispatchDenoiser, linear_depth_bounds) == 424);
    assert!(offset_of!(DispatchDenoiser, render_size) == 432);
    assert!(offset_of!(DispatchDenoiser, frame_index) == 440);
    assert!(offset_of!(DispatchDenoiser, flags) == 444);
    assert!(size_of::<DispatchDenoiser>() == 448);
};

fn held<T>(lock: &'static Mutex<T>) -> MutexGuard<'static, T> {
    lock.lock().unwrap_or_else(|e| e.into_inner())
}

// ---- Whether it is to be had --------------------------------------------------------------------------------------------------------------

/// `LARP_FSR_RAY_REGEN` as the probe takes it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Probe {
    /// By the card: an RDNA 4 one only.
    Auto,
    On,
    Off,
}

fn parse_probe(value: Option<&str>) -> Probe {
    match value.map(|v| v.trim().to_ascii_lowercase()).as_deref() {
        Some("1" | "on" | "true" | "yes") => Probe::On,
        Some("0" | "off" | "false" | "no") => Probe::Off,
        _ => Probe::Auto,
    }
}

fn probe_asked() -> Probe {
    static ASKED: OnceLock<Probe> = OnceLock::new();
    *ASKED.get_or_init(|| parse_probe(std::env::var("LARP_FSR_RAY_REGEN").ok().as_deref()))
}

/// Why nothing is loaded or probed for `asked` on a card of `arch` (`amd`: of AMD's); `None`: it is.
fn not_probed(asked: Probe, arch: Arch, amd: bool) -> Option<String> {
    match (asked, arch) {
        (Probe::Off, _) => Some("LARP_FSR_RAY_REGEN=0".to_owned()),
        _ if !amd => Some("not an AMD card (AMD has it for the Radeon RX 9000 only)".to_owned()),
        (Probe::On, _) | (Probe::Auto, Arch::Rdna4) => None,
        (Probe::Auto, Arch::Other) => Some("not an AMD RDNA 4 card (AMD has it for the Radeon RX 9000 only; LARP_FSR_RAY_REGEN=1 probes anyway)".to_owned()),
        (Probe::Auto, arch) => Some(format!("an AMD {} card, and AMD has it for RDNA 4 (Radeon RX 9000) only (LARP_FSR_RAY_REGEN=1 probes anyway)", arch.name())),
    }
}

/// `major.minor.patch` of a version the runtime names (`"1.2.1"`), as `FFX_DENOISER_MAKE_VERSION` packs it.
fn version_of(name: &str) -> Option<u32> {
    let mut parts = name.trim().split(|c: char| !c.is_ascii_digit()).filter(|p| !p.is_empty());
    let mut next = || parts.next().and_then(|p| p.parse::<u32>().ok());
    let (major, minor, patch) = (next()?, next().unwrap_or(0), next().unwrap_or(0));
    (major < 1024 && minor < 1024 && patch < 4096).then(|| make_version(major, minor, patch))
}

/// The denoiser loaded beside AMD's loader, before the loader is ([`preload`]), or why not.
static PRELOADED: OnceLock<Result<PathBuf, String>> = OnceLock::new();

/// Loads the denoiser in `folder` before AMD's loader is loaded from there, as [`super::fsr`] does the upscaler (the loader asks for it by
/// name alone, and Windows answers that with the module of the name already loaded): only on a card it is probed on ([`not_probed`]) and
/// only when it and the loader are AMD-signed. Nothing else is done here; [`probe`] says how it went.
pub(super) fn preload(folder: &Path) {
    let _ = PRELOADED.set(preload_from(folder, super::card::arch(), super::card::amd()));
}

fn preload_from(folder: &Path, arch: Arch, amd: bool) -> Result<PathBuf, String> {
    use windows_sys::Win32::System::LibraryLoader::{GetModuleFileNameW, GetModuleHandleW, LOAD_WITH_ALTERED_SEARCH_PATH, LoadLibraryExW};
    if let Some(why) = not_probed(probe_asked(), arch, amd) {
        return Err(why);
    }
    let path = folder.join(DLL);
    if !path.is_file() {
        return Err(format!(
            "{DLL} is not beside AMD's loader in {} (FidelityFX SDK v2.4.0, Kits/FidelityFX/signedbin/, AMD-signed; the launcher's Get dependencies has it for an RX 9000)",
            folder.display()
        ));
    }
    sign::amd(&folder.join(LOADER)).map_err(|why| format!("AMD's loader is not AMD-signed ({why}); the denoiser is not asked for"))?;
    let signer = sign::amd(&path).map_err(|why| format!("{why}; it is not loaded"))?;
    let wide = |p: &std::ffi::OsStr| -> Vec<u16> { std::os::windows::ffi::OsStrExt::encode_wide(p).chain([0]).collect() };
    let file_of = |module: *mut c_void| {
        let mut name = [0u16; 1024];
        // SAFETY: a loaded module, and a buffer of the length given.
        let n = unsafe { GetModuleFileNameW(module, name.as_mut_ptr(), name.len() as u32) } as usize;
        (n > 0 && n < name.len()).then(|| PathBuf::from(String::from_utf16_lossy(&name[..n])))
    };
    // SAFETY: a text with an end; the handle is only read.
    let earlier = unsafe { GetModuleHandleW(wide(std::ffi::OsStr::new(DLL)).as_ptr()) };
    if !earlier.is_null() {
        // (One of that name loaded before from elsewhere is the one the loader gets.)
        let file = file_of(earlier).ok_or("a denoiser of that name is loaded, from a place Windows does not say")?;
        sign::amd(&file).map_err(|why| format!("the {DLL} loaded before is not AMD's ({why})"))?;
        return Ok(file);
    }
    let path = std::path::absolute(&path).map_err(|e| e.to_string())?;
    // SAFETY: a text with an end. (What it needs is looked for beside it.)
    let module = unsafe { LoadLibraryExW(wide(path.as_os_str()).as_ptr(), std::ptr::null_mut(), LOAD_WITH_ALTERED_SEARCH_PATH) };
    if module.is_null() {
        return Err(format!("{} cannot be loaded: {}", path.display(), std::io::Error::last_os_error()));
    }
    let file = file_of(module).unwrap_or(path);
    tracing::info!("FSR Ray Regeneration: {} (signed by {signer}) loaded before AMD's loader asks for it", file.display());
    Ok(file)
}

/// The probe's answer: the denoiser versions AMD's runtime offers this card (the newest first), or why there are none.
static ANSWER: OnceLock<Result<Vec<String>, String>> = OnceLock::new();

/// Asks AMD's runtime, once it is ready ([`super::fsr::install`]), whether it makes a denoiser on this card, and says so. Nothing is asked
/// where nothing was loaded ([`preload`]).
pub(super) fn probe(device: &ID3D12Device) {
    match ANSWER.get_or_init(|| probe_with(device)) {
        Ok(versions) => tracing::info!("FSR Ray Regeneration: to be had (denoiser {}); runs while the row fsr_ray_regen is on and FSR upscales", versions.join(", ")),
        Err(why) => tracing::info!("FSR Ray Regeneration: not to be had: {why}"),
    }
}

fn probe_with(device: &ID3D12Device) -> Result<Vec<String>, String> {
    PRELOADED.get().cloned().unwrap_or_else(|| Err("AMD's loader was not readied".to_owned()))?;
    let library = fsr::library().ok_or("AMD's FidelityFX runtime is not loaded")?;
    let offered = fsr::offered(library, device, CREATE);
    if offered.is_empty() {
        return Err(format!("AMD's loader offers no denoiser on this card ({DLL} loaded, but no version for this card or loader)"));
    }
    let version = offered.first().and_then(|(_, name)| version_of(name)).unwrap_or(HEADER_VERSION);
    let names: Vec<String> = offered.into_iter().map(|(_, name)| name).collect();
    // (Made and given back at once: whether the runtime makes one on this card.)
    let made = Denoiser::new(library, device, PROBE_SIZE, version, 0)
        .map_err(|why| format!("AMD's runtime refuses a denoiser on this card ({why}; offered {})", names.join(", ")))?;
    drop(made);
    Ok(names)
}

/// Whether the probe made a denoiser on this card (`false` before it, or without one).
pub(crate) fn available() -> bool {
    ANSWER.get().is_some_and(Result::is_ok)
}

/// What the menu knows of it: `None` before the probe (nothing greyed), else whether it is to be had.
pub(crate) fn known() -> Option<bool> {
    ANSWER.get().map(Result::is_ok)
}

// ---- The row, and how it stands ------------------------------------------------------------------------------------------------------------

/// The row and how it went since it was turned on; all but the counting kept apart from the card, for the tests.
#[derive(Debug, Default)]
struct Machine {
    on: bool,
    /// Off for the run until the row is turned off and on, and why.
    broken: Option<String>,
    failures: u32,
    /// The next dispatch starts the denoiser's history anew (a picture went without it).
    need_reset: bool,
    /// Why the last picture was upscaled from the engine's own; none when the denoiser ran.
    fell_back: Option<String>,
    /// It denoised one since it was turned on (for how long the guides may go without how far mirrored light went).
    denoised: bool,
}

/// What a turn of the machine has the log say.
#[derive(Debug, PartialEq, Eq)]
enum Said {
    Nothing,
    Active,
    Raw(String),
    Broken(String),
}

impl Machine {
    /// The row set. Turned on again it tries anew.
    fn ask(&mut self, on: bool) {
        if on && !self.on {
            *self = Machine { on: true, need_reset: true, ..Machine::default() };
        }
        self.on = on;
    }

    fn runs(&self) -> bool {
        self.on && self.broken.is_none()
    }

    /// A picture went through the denoiser.
    fn denoised(&mut self) -> Said {
        self.failures = 0;
        let first = !std::mem::replace(&mut self.denoised, true);
        if self.fell_back.take().is_some() || first { Said::Active } else { Said::Nothing }
    }

    /// A picture was upscaled from the engine's own, for `why`; the next one starts anew.
    fn raw(&mut self, why: &str) -> Said {
        self.need_reset = true;
        if self.fell_back.as_deref() == Some(why) {
            return Said::Nothing;
        }
        self.fell_back = Some(why.to_owned());
        Said::Raw(why.to_owned())
    }

    /// AMD's runtime refused a dispatch: after [`FAILURES_TO_STOP`] in a row it is off.
    fn refused(&mut self, why: &str) -> Said {
        self.failures += 1;
        if self.failures >= FAILURES_TO_STOP {
            return self.broke(&format!("AMD's runtime refused the denoiser {FAILURES_TO_STOP} times in a row ({why})"));
        }
        self.raw(why)
    }

    /// Something of ours or AMD's cannot be made: off until the row is turned off and on.
    fn broke(&mut self, why: &str) -> Said {
        self.need_reset = true;
        if self.broken.is_some() {
            return Said::Nothing;
        }
        self.broken = Some(why.to_owned());
        Said::Broken(why.to_owned())
    }

    /// Whether this dispatch starts the history anew: one asked for, the engine's reset, or a new context.
    fn reset(&mut self, engine: bool, made_now: bool) -> bool {
        std::mem::take(&mut self.need_reset) || engine || made_now
    }
}

static MACHINE: Mutex<Machine> = Mutex::new(Machine { on: false, broken: None, failures: 0, need_reset: false, fell_back: None, denoised: false });
/// [`Machine::runs`], for the one load a draw or an upscale costs while it is off.
static RUNS: AtomicBool = AtomicBool::new(false);

fn with_machine<T>(f: impl FnOnce(&mut Machine) -> T) -> T {
    let mut m = held(&MACHINE);
    let out = f(&mut m);
    RUNS.store(m.runs(), Relaxed);
    out
}

fn say(said: Said) {
    match said {
        Said::Nothing => {}
        Said::Active => tracing::info!("FSR Ray Regeneration: active (AMD's denoiser, then FSR)"),
        Said::Raw(why) => tracing::info!("FSR Ray Regeneration: FSR upscales the engine's own picture for now ({why})"),
        Said::Broken(why) => tracing::warn!("FSR Ray Regeneration: off for this run ({why}); FSR upscales the engine's own picture (turn the row off and on to try again)"),
    }
}

/// The row `fsr_ray_regen` (or `LARP_FSR_RAY_REGEN`, which goes first): from any thread, the next picture takes it. Turned off, what it made
/// is let go once lists on their way are through with it.
pub(crate) fn ask(on: bool) {
    with_machine(|m| m.ask(on));
    if on && !available() {
        static SAID: std::sync::Once = std::sync::Once::new();
        SAID.call_once(|| tracing::info!("FSR Ray Regeneration: asked for, but not to be had in this run (the start's line says why)"));
    }
    if !on {
        let mut slot = held(&SLOT);
        let now = Instant::now();
        let slot = &mut *slot;
        slot.left.extend(slot.denoiser.take().map(|d| (now, Left::Denoiser(d))));
        slot.left.extend(slot.textures.take().map(|t| (now, Left::Textures(t))));
        slot.previous = None;
        slot.left.retain(|(since, _)| since.elapsed() < KEPT);
    }
}

/// Whether it is to denoise the pictures: asked, to be had, not given up. Two loads.
#[inline]
pub(super) fn on() -> bool {
    RUNS.load(Relaxed) && available()
}

/// Whether the engine's own filters of its traced reflections are to stand down for it ([`super::rr`]): it runs, with FSR wished.
pub(super) fn filters_wanted_off() -> bool {
    on() && super::upscaler::fsr_wished()
}

// ---- Tuning ---------------------------------------------------------------------------------------------------------------------------------

/// The knobs (the module's comment), read once.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Tuning {
    stability: f32,
    /// `None`: by the exposure ([`MAX_RADIANCE`] with one, AMD's without); `Some(0)`: AMD's.
    max_radiance: Option<f32>,
    split: Split,
    diffuse_hit: f32,
    bypass: f32,
    validation: bool,
}

fn parse_float(value: Option<&str>, range: std::ops::RangeInclusive<f32>) -> Option<f32> {
    value?.trim().parse::<f32>().ok().filter(|v| v.is_finite() && range.contains(v))
}

fn tuning_from(var: impl Fn(&str) -> Option<String>) -> Tuning {
    Tuning {
        stability: parse_float(var("LARP_FSR_RAY_REGEN_STABILITY").as_deref(), 0.0..=1.0).unwrap_or(0.5),
        max_radiance: parse_float(var("LARP_FSR_RAY_REGEN_MAX_RADIANCE").as_deref(), 0.0..=65504.0),
        split: Split::parse(var("LARP_FSR_RAY_REGEN_SPLIT").as_deref()),
        diffuse_hit: parse_float(var("LARP_FSR_RAY_REGEN_DIFFUSE_HIT").as_deref(), 0.01..=65000.0).unwrap_or(10.0),
        bypass: parse_float(var("LARP_FSR_RAY_REGEN_BYPASS").as_deref(), 0.0..=16.0).unwrap_or(1.0),
        validation: var("LARP_FSR_RAY_REGEN_VALIDATION").is_some_and(|v| matches!(v.trim(), "1" | "on" | "true")),
    }
}

fn tuning() -> &'static Tuning {
    static TUNING: OnceLock<Tuning> = OnceLock::new();
    TUNING.get_or_init(|| tuning_from(|name| std::env::var(name).ok()))
}

/// The maximum radiance a context is set to (`None`: AMD's own), with or without the engine's exposure normalising the signals.
fn max_radiance(t: &Tuning, normalised: bool) -> Option<f32> {
    match t.max_radiance {
        Some(v) if v > 0.0 => Some(v),
        Some(_) => None,
        None => normalised.then_some(MAX_RADIANCE),
    }
}

// ---- The context ----------------------------------------------------------------------------------------------------------------------------

/// A denoiser context of AMD's runtime, given back when it goes (only once lists on their way are through with it: [`Left`]).
struct Denoiser {
    context: *mut c_void,
    library: &'static fsr::Library,
    max: [u32; 2],
    normalised: bool,
    frame: u32,
}

// SAFETY: the runtime's name for something, used under the slot's lock.
unsafe impl Send for Denoiser {}

impl Drop for Denoiser {
    fn drop(&mut self) {
        // SAFETY: a context the runtime made, which nothing still to run uses.
        let said = unsafe { (self.library.destroy)(&mut self.context, std::ptr::null()) };
        if said != 0 {
            tracing::warn!("FSR Ray Regeneration: a denoiser context is not given back ({said})");
        }
    }
}

impl Denoiser {
    fn new(library: &'static fsr::Library, device: &ID3D12Device, render: [u32; 2], version: u32, flags: u32) -> Result<Denoiser, String> {
        let mut backend = fsr::Backend { header: alone(fsr::BACKEND), device: device.as_raw() };
        let mut create = CreateDenoiser {
            header: Header { kind: CREATE, next: &mut backend.header },
            version,
            max_render: render,
            signal_flags: SIGNALS,
            checkerboard_signal_flags: 0,
            flags,
        };
        let mut context = std::ptr::null_mut();
        // SAFETY: a chain of the runtime's public descriptions, there for the call; no allocation callbacks.
        let said = unsafe { (library.create)(&mut context, &mut create.header, std::ptr::null()) };
        if said != 0 || context.is_null() {
            return Err(format!("result {said}"));
        }
        Ok(Denoiser { context, library, max: render, normalised: false, frame: 0 })
    }

    /// One key of the context: a single number. The runtime's answer (0: taken).
    fn configure(&mut self, key: u64, value: f32) -> u32 {
        let Some(configure) = self.library.configure else { return u32::MAX };
        let desc = ConfigureKeyValue { header: alone(CONFIGURE_KEYVALUE), key, count: 1, data: (&raw const value).cast() };
        // SAFETY: the runtime's context, and a description there for the call.
        unsafe { configure(&mut self.context, &desc.header) }
    }

    /// One for a scene of `render`, set up as the knobs say.
    fn for_scene(library: &'static fsr::Library, device: &ID3D12Device, render: [u32; 2], normalised: bool) -> Result<Denoiser, String> {
        let t = tuning();
        let mut made = Denoiser::new(library, device, render, HEADER_VERSION, if t.validation { CREATE_VALIDATION } else { 0 })
            .map_err(|why| format!("AMD's runtime does not make the denoiser ({why})"))?;
        made.normalised = normalised;
        let stability = made.configure(KEY_STABILITY_BIAS, t.stability);
        let radiance = max_radiance(t, normalised);
        let radiance_said = radiance.map(|v| made.configure(KEY_MAX_RADIANCE, v));
        let runs = fsr::provider(library, &mut made.context);
        tracing::info!(
            "FSR Ray Regeneration: a denoiser for at most {render:?}: stability {} ({stability}), maximum radiance {radiance:?} ({radiance_said:?}), exposure normalised {normalised}, split {:?}, diffuse hit {} m, around {}, validation {}: {}",
            t.stability,
            t.split,
            t.diffuse_hit,
            t.bypass,
            t.validation,
            runs.as_deref().unwrap_or("?"),
        );
        Ok(made)
    }
}

// ---- A picture ------------------------------------------------------------------------------------------------------------------------------

/// What lists on their way may still use, let go.
enum Left {
    Denoiser(#[allow(dead_code, reason = "held until it is dropped")] Denoiser),
    Textures(#[allow(dead_code, reason = "held until they are dropped")] pass::Textures),
}

/// The camera the last denoised picture was seen from.
#[derive(Clone, Copy)]
struct Previous {
    basis: Basis,
    eye: [f32; 3],
}

/// What a picture is made with, kept from one to the next.
struct Slot {
    programs: Option<pass::Programs>,
    denoiser: Option<Denoiser>,
    textures: Option<pass::Textures>,
    previous: Option<Previous>,
    left: Vec<(Instant, Left)>,
}

// SAFETY: D3D12's objects are free-threaded; the runtime's context is used under this lock.
unsafe impl Send for Slot {}

static SLOT: Mutex<Slot> = Mutex::new(Slot { programs: None, denoiser: None, textures: None, previous: None, left: Vec::new() });

/// What the engine's FSR call hands over ([`super::dlss`]): its textures, each at [`Is::Read`], and the numbers of its description.
pub(super) struct Upscale<'a> {
    pub(super) colour: &'a Tex,
    pub(super) depth: &'a Tex,
    pub(super) vectors: &'a Tex,
    pub(super) exposure: Option<&'a Tex>,
    pub(super) reactive: Option<&'a Tex>,
    pub(super) render: [u32; 2],
    pub(super) output: [u32; 2],
    pub(super) vectors_scale: [f32; 2],
    pub(super) jitter: [f32; 2],
    pub(super) pre_exposure: f32,
    pub(super) reset: bool,
    /// The description's near and far planes.
    pub(super) planes: [f32; 2],
    pub(super) vectors_at_output: bool,
}

/// What there is to denoise the picture `wanted` with, as Ray Reconstruction finds it ([`super::rr`]); `None`: it is not to run, or something
/// is missing (the picture is upscaled from the engine's own, which the log says).
pub(super) fn find(r: &Renderer, wanted: &rr::Wanted) -> Option<rr::Found> {
    if !on() {
        return None;
    }
    let denoised = held(&MACHINE).denoised;
    match rr::found(r, wanted, denoised) {
        Ok(found) => Some(found),
        Err(why) => {
            say(with_machine(|m| m.raw(&why)));
            None
        }
    }
}

/// The hook at the engine's FSR call (`super::dlss`, with AMD's FSR and [`find`]'s answer): the picture denoised and composed, recorded into
/// `list` where the call stands. Some: the composed picture, at [`Is::Read`] (FSR takes it in the place of the engine's, then it goes home).
/// None: FSR upscales the engine's own.
pub(super) fn before_upscale(device: &ID3D12Device, list: &ID3D12GraphicsCommandList7, found: &rr::Found, up: &Upscale) -> Option<ID3D12Resource> {
    let made = regenerate(&mut held(&SLOT), device, list, found, up);
    let said = with_machine(|m| match &made {
        Ok(_) => m.denoised(),
        Err(Why::Raw(why)) => m.raw(why),
        Err(Why::Refused(why)) => m.refused(why),
        Err(Why::Broke(why)) => m.broke(why),
    });
    say(said);
    made.ok()
}

/// Why a picture went without it.
enum Why {
    /// This picture only.
    Raw(String),
    /// AMD's runtime refused the dispatch.
    Refused(String),
    /// Something that cannot be made: off for the run.
    Broke(String),
}

/// The camera of a picture, as the prepass and AMD's denoiser take it.
#[derive(Clone, Copy, Debug)]
struct Camera {
    basis: Basis,
    eye: [f32; 3],
    /// From the world to the camera and on to the picture, left-handed (`+Z` the way it looks, as AMD's samples have it).
    view: Matrix,
    projection: Matrix,
    /// Linear depth is `depth[0] / (depth + depth[1])`.
    depth: [f32; 2],
}

/// The camera of Ray Reconstruction's `world` (from the world to the camera, right-handed, looking down `-Z`, row vectors) and `projection`
/// (without the jitter).
fn camera_of(world: &Matrix, projection: &Matrix) -> Camera {
    let column = |c: usize| [world[0][c], world[1][c], world[2][c]];
    let (right, up, back) = (column(0), column(1), column(2));
    let eye = std::array::from_fn(|i| -(world[3][0] * right[i] + world[3][1] * up[i] + world[3][2] * back[i]));
    let mut view = *world;
    view.iter_mut().for_each(|row| row[2] = -row[2]);
    let mut lh = *projection;
    lh[2] = lh[2].map(|v| -v);
    Camera {
        basis: Basis { right, up, forward: back.map(|v| -v), projection: [projection[0][0], projection[1][1]] },
        eye,
        view,
        projection: lh,
        depth: [projection[3][2], projection[2][2]],
    }
}

/// The denoiser's bounds of linear depth and the distance from which a texel is the sky (`f32::MAX`: only where its depth says so), by the
/// projection's depth at 0 and 1 and the description's planes; `None`: no near distance.
fn depth_bounds(depth: [f32; 2], planes: [f32; 2]) -> Option<([f32; 2], f32)> {
    let at = |d: f32| depth[0] / (d + depth[1]);
    let ends = [at(0.0), at(1.0)];
    let usable = |v: &f32| v.is_finite() && *v > 0.0;
    let near = ends.iter().copied().filter(usable).reduce(f32::min)?;
    let (far, sky) = if ends.iter().all(usable) {
        let far = ends[0].max(ends[1]);
        (far, far * 0.999)
    } else {
        (planes.iter().copied().filter(usable).reduce(f32::max).unwrap_or(1e6).min(1e6), f32::MAX)
    };
    (far > near).then_some(([near * 0.5, far * 0.999], sky))
}

/// The camera is one the denoiser can take: finite matrices and place, axes of length one (OpenNR: a title's matrices of FLT_MAX gave NaN and no
/// output).
fn camera_usable(c: &Camera) -> bool {
    let finite = |v: &[f32]| v.iter().all(|x| x.is_finite());
    let unit = |v: [f32; 3]| (v.iter().map(|x| x * x).sum::<f32>() - 1.0).abs() < 1e-2;
    c.view.iter().chain(&c.projection).all(|r| finite(r))
        && finite(&c.eye)
        && [c.basis.right, c.basis.up, c.basis.forward].into_iter().all(unit)
        && c.basis.projection.iter().all(|p| p.is_finite() && *p > 0.0)
}

/// The engine's vectors to `PreviousUV - CurrentUV` (FSR's convention: the vectors times its `motionVectorScale` are pixels of the render,
/// or of the output with vectors at the output's size), and a render pixel to a vector texel.
fn vector_scales(scale: [f32; 2], render: [u32; 2], output: [u32; 2], at_output: bool) -> ([f32; 2], [f32; 2]) {
    let over = if at_output { output } else { render };
    let scale = scale.map(|s| if s == 0.0 || !s.is_finite() { 1.0 } else { s });
    let uv = [scale[0] / over[0].max(1) as f32, scale[1] / over[1].max(1) as f32];
    let texel = if at_output { [output[0] as f32 / render[0].max(1) as f32, output[1] as f32 / render[1].max(1) as f32] } else { [1.0, 1.0] };
    (uv, texel)
}

/// The format a program reads an engine texture in.
fn seen(t: &Tex) -> DXGI_FORMAT {
    t.view_format(0, false, 0).map(|f| DXGI_FORMAT(f as i32)).unwrap_or_else(|| plain(DXGI_FORMAT(t.format as i32)))
}

fn regenerate(slot: &mut Slot, device: &ID3D12Device, list: &ID3D12GraphicsCommandList7, found: &rr::Found, up: &Upscale) -> Result<ID3D12Resource, Why> {
    let raw = |why: &str| Why::Raw(why.to_owned());
    slot.left.retain(|(since, _)| since.elapsed() < KEPT);
    let library = fsr::library().ok_or_else(|| Why::Broke("AMD's FidelityFX runtime is not loaded".into()))?;
    let camera = camera_of(&found.view.of_world(), &found.view.projection);
    if !camera_usable(&camera) {
        return Err(raw("the camera is not one the denoiser can take"));
    }
    let (bounds, far_bound) = depth_bounds(camera.depth, up.planes).ok_or_else(|| raw("the camera's depth has no near distance"))?;
    let depth_format = up.depth.view_format(0, false, 0).ok_or_else(|| raw("the depth cannot be read"))?;
    if slot.programs.is_none() {
        slot.programs = Some(pass::Programs::new(device).map_err(|why| Why::Broke(format!("our programs for it are not made: {why}")))?);
    }
    let guides = rr::guides(device, list, found, up.render, None).map_err(|why| Why::Broke(format!("the guides are not made: {why}")))?;
    if slot.textures.as_ref().is_some_and(|t| t.size != up.render) {
        slot.left.extend(slot.textures.take().map(|t| (Instant::now(), Left::Textures(t))));
    }
    if slot.textures.is_none() {
        slot.textures = Some(pass::Textures::new(device, up.render).map_err(|why| Why::Broke(format!("our textures for it are not made: {why}")))?);
    }
    let normalised = up.exposure.is_some();
    let fits = |d: &Denoiser| up.render[0] <= d.max[0] && up.render[1] <= d.max[1] && d.normalised == normalised;
    let made_now = !slot.denoiser.as_ref().is_some_and(fits);
    if made_now {
        slot.left.extend(slot.denoiser.take().map(|d| (Instant::now(), Left::Denoiser(d))));
        slot.denoiser = Some(Denoiser::for_scene(library, device, up.render, normalised).map_err(Why::Broke)?);
    }
    let reset = held(&MACHINE).reset(up.reset, made_now);
    let previous = std::mem::replace(&mut slot.previous, Some(Previous { basis: camera.basis, eye: camera.eye })).filter(|_| !reset);
    let (previous_basis, position_delta) = match previous {
        Some(p) => (p.basis, std::array::from_fn(|i| p.eye[i] - camera.eye[i])),
        None => (camera.basis, [0.0; 3]),
    };
    let t = tuning();
    let (mv_scale, mv_texel) = vector_scales(up.vectors_scale, up.render, up.output, up.vectors_at_output);
    let flags = if previous.is_some() { pass::HAS_PREVIOUS } else { 0 }
        | if normalised { pass::HAS_EXPOSURE } else { 0 }
        | if up.reactive.is_some() && t.bypass > 0.0 { pass::HAS_REACTIVE } else { 0 };
    let words = pass::constants(&pass::Params {
        size: up.render,
        flags,
        split: t.split,
        depth: camera.depth,
        pre_exposure: if up.pre_exposure > 0.0 && up.pre_exposure.is_finite() { up.pre_exposure } else { 1.0 },
        diffuse_hit: t.diffuse_hit,
        mv_scale,
        mv_texel,
        bypass_gain: t.bypass,
        // (Four render pixels: the engine's vector and the still reprojection agree within it.)
        static_mv_error: 4.0 / up.render[0].max(1) as f32,
        far_bound,
        camera: camera.basis,
        previous: previous_basis,
        position_delta,
    });
    let engine = pass::Engine {
        colour: (&up.colour.resource, seen(up.colour)),
        depth: (&up.depth.resource, DXGI_FORMAT(depth_format as i32)),
        vectors: (&up.vectors.resource, seen(up.vectors)),
        reactive: up.reactive.filter(|_| flags & pass::HAS_REACTIVE != 0).map(|r| (&r.resource, seen(r))),
        exposure: up.exposure.map(|e| (&e.resource, seen(e))),
    };
    let (Some(programs), Some(ours), Some(denoiser)) = (&mut slot.programs, &slot.textures, &mut slot.denoiser) else {
        return Err(Why::Broke("what it is made with is gone".into()));
    };
    pass::prepass(device, list, programs, &engine, &guides, ours, &words);

    // The denoiser: what it reads at `Read`, what it writes at `Written`, as its description says; all of it home again behind it.
    let reads = [&ours.linear_depth, &ours.motion, &ours.normals, &ours.diffuse_in, &ours.specular_in, &guides[0], &guides[1]];
    let writes = [&ours.diffuse_out, &ours.specular_out];
    reads.iter().for_each(|r| turn(list, r, Is::Home, Is::Read));
    writes.iter().for_each(|w| turn(list, w, Is::Home, Is::Written));
    let read = |r: &ID3D12Resource| fsr::describe(r, fsr::READ);
    let written = |r: &ID3D12Resource| fsr::describe(r, fsr::WRITTEN);
    let mut specular = DispatchSignal {
        header: alone(DISPATCH_INDIRECT_SPECULAR),
        signal: Signal { input: read(&ours.specular_in), output: written(&ours.specular_out), checkerboard_origin: 0 },
    };
    let mut diffuse = DispatchSignal {
        header: Header { kind: DISPATCH_INDIRECT_DIFFUSE, next: &mut specular.header },
        signal: Signal { input: read(&ours.diffuse_in), output: written(&ours.diffuse_out), checkerboard_origin: 0 },
    };
    let frame_index = denoiser.frame;
    denoiser.frame = denoiser.frame.wrapping_add(1);
    let desc = DispatchDenoiser {
        header: Header { kind: DISPATCH_DENOISER, next: &mut diffuse.header },
        command_list: list.as_raw(),
        linear_depth: read(&ours.linear_depth),
        motion_vectors: read(&ours.motion),
        normals: read(&ours.normals),
        specular_albedo: read(&guides[1]),
        diffuse_albedo: read(&guides[0]),
        motion_vector_scale: [1.0, 1.0, 1.0],
        jitter: up.jitter,
        camera_position_delta: position_delta,
        view: camera.view,
        projection: camera.projection,
        linear_depth_bounds: bounds,
        render_size: up.render,
        frame_index,
        flags: DISPATCH_NON_ENCODED_ALBEDO | if reset || frame_index == 0 { DISPATCH_RESET } else { 0 },
    };
    // SAFETY: the runtime's context, used under the slot's lock; an open list of ours; textures that stay until the card is through with
    // them; the chain there for the call.
    let said = unsafe { (library.dispatch)(&mut denoiser.context, &desc.header) };
    pass::after_denoiser(list);
    reads.iter().for_each(|r| turn(list, r, Is::Read, Is::Home));
    writes.iter().for_each(|w| turn(list, w, Is::Written, Is::Home));
    if said != 0 {
        return Err(Why::Refused(format!("AMD's runtime refuses the denoiser ({said})")));
    }
    pass::compose(device, list, programs, &engine, &guides, ours, &words);
    Ok(ours.composed.clone())
}

#[cfg(test)]
#[path = "rayregen_tests.rs"]
mod tests;
