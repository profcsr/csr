//! Intel XeSS frame generation (the settings' `frame_generator = xess` with `frame_generation` 2x, or 3x and 4x on
//! Intel Arc and with the private unlock) from Intel's `libxess_fg.dll` and `libxell.dll`, looked for in the folder
//! `LARP_XESS_PATH` names, else `xess\` or `optiscaler\` beside the program, and loaded only when XeSS is chosen.
//! Unlike [`super::dlssg`], whose pictures [`super::screen`]'s own pacer shows, XeSS FG is a swap chain: Intel's
//! proxy is made in place of ours ([`swap_chain`]) and generates and paces the pictures itself at each present. It
//! needs Intel's latency library (XeLL) beside it, whose markers carry each frame's number.
//!
//! Each frame's inputs are the ones the upscaler's call gives frame generation ([`super::generate::copied`]: our
//! copies of its depth and movements, its jitter and the movements' scale, the camera), tagged on the list that draws
//! the frame into the window's buffer ([`tag`]), with the picture as the window shows it before the interface and our
//! panels are laid over it as the picture without the interface: they are kept out of the generated pictures. Works
//! with FSR and DLSS, not with the title's own upscaler (no call of ours gives the inputs).
//!
//! Ported from larp (`crates/larp-gpu/src/xefg.rs`, itself from skuza-oss/vodka and MrEikka/jaxe, GPL-3.0 as this
//! program). Chosen while the game runs, the window's buffers are made anew as Intel's, and as ours again for another
//! generator or with frame generation off ([`super::fgswitch`]); that needs the SDK's teardown ([`can_remake`]), else
//! Intel's swap chain stays for the run. The multiplier follows the menu within what the card offers ([`follow_count`]):
//! Intel's library holds it to 2x off Intel's cards, and nothing of it is altered.

use std::ffi::{CStr, c_char, c_void};
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, AtomicPtr, AtomicU8, AtomicU32, AtomicU64, Ordering::{Acquire, Relaxed, Release}};
use std::sync::{Mutex, OnceLock};

use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Direct3D12::{D3D12_RESOURCE_STATE_COMMON, D3D12_RESOURCE_STATES, ID3D12CommandQueue, ID3D12Device, ID3D12GraphicsCommandList7, ID3D12Resource};
use windows::Win32::Graphics::Dxgi::{DXGI_SWAP_CHAIN_DESC1, IDXGIFactory2, IDXGISwapChain3, IDXGISwapChain4};
use windows::core::{GUID, Interface};

type Handle = *mut c_void;
type LogFn = unsafe extern "C" fn(*const c_char, u32, *mut c_void);

const SUCCESS: i32 = 0;

/// Intel's results: 0 success, above 0 warnings (an old driver, a card not Intel's), below 0
/// failures. A warning goes on as a success does (tequila ddb31a3cc7).
fn ok(code: i32) -> bool {
    code >= SUCCESS
}
// xefg_swapchain.h, xefg_swapchain_d3d12.h, xell.h (XeSS SDK 3.0).
const INIT_INVERTED_DEPTH: u32 = 1 << 0;
const INIT_HIGH_RES_MV: u32 = 1 << 2;
const INIT_JITTERED_MV: u32 = 1 << 4;
const RES_HUDLESS_COLOR: u32 = 0;
const RES_DEPTH: u32 = 1;
const RES_MOTION_VECTOR: u32 = 2;
/// `XEFG_SWAPCHAIN_RES_UI`: the library's own names of its resources are, in this order, HUDLESS_COLOR, DEPTH, MOTION_VECTORS, UI,
/// BACKBUFFER (libxess_fg.dll 1.3.1).
const RES_UI: u32 = 3;
const RV_ONLY_NOW: u32 = 1;
/// `XEFG_SWAPCHAIN_UI_MODE_HUDLESS_UITEXTURE`: the scene is generated from the HUD-less colour and the UI texture laid over each picture shown.
/// (libxess_fg.dll 1.3.1 checks a mode's resources by the mode: 2 wants the UI texture, 4 the HUD-less colour, 3 and 5 both.)
const UI_MODE_HUDLESS_UITEXTURE: u32 = 3;
/// `XEFG_SWAPCHAIN_UI_MODE_BACKBUFFER_HUDLESS`: the interface found where the back buffer differs from the HUD-less colour.
const UI_MODE_BACKBUFFER_HUDLESS: u32 = 4;
const LOG_WARNING: u32 = 2;
const XELL_SIMULATION_START: u32 = 0;
const XELL_SIMULATION_END: u32 = 1;
const XELL_RENDERSUBMIT_START: u32 = 2;
const XELL_RENDERSUBMIT_END: u32 = 3;
const XELL_PRESENT_START: u32 = 4;
const XELL_PRESENT_END: u32 = 5;

#[repr(C)]
struct InitParams {
    application_swap_chain: *mut c_void,
    init_flags: u32,
    max_interpolated_frames: u32,
    creation_node_mask: u32,
    visible_node_mask: u32,
    temp_buffer_heap: *mut c_void,
    buffer_heap_offset: u64,
    temp_texture_heap: *mut c_void,
    texture_heap_offset: u64,
    pipeline_library: *mut c_void,
    ui_mode: u32,
}

#[repr(C)]
struct ResourceData {
    kind: u32,
    validity: u32,
    base: [u32; 2],
    size: [u32; 2],
    resource: *mut c_void,
    incoming_state: i32,
}

#[repr(C)]
struct FrameConstants {
    view: [f32; 16],
    projection: [f32; 16],
    jitter: [f32; 2],
    motion_scale: [f32; 2],
    reset_history: u32,
    frame_render_time: f32,
}

#[repr(C)]
#[derive(Default)]
struct PresentStatus {
    frames_presented: u32,
    frame_gen_result: i32,
    is_frame_gen_enabled: u32,
}

#[repr(C)]
#[derive(Default)]
struct Properties {
    required_descriptor_count: u32,
    temp_buffer_heap_size: u64,
    temp_texture_heap_size: u64,
    constant_buffer_size: u64,
    max_supported_interpolations: u32,
}

#[repr(C)]
#[derive(Default)]
struct Version {
    major: u16,
    minor: u16,
    patch: u16,
    reserved: u16,
}

#[repr(C)]
struct SleepParams {
    minimum_interval_us: u32,
    bits: u32,
}

const _: () = {
    assert!(size_of::<InitParams>() == 72);
    assert!(size_of::<ResourceData>() == 40);
    assert!(size_of::<FrameConstants>() == 152);
    assert!(size_of::<Properties>() == 40);
};

struct Api {
    create: unsafe extern "C" fn(*mut c_void, *mut Handle) -> i32,
    set_logging: unsafe extern "C" fn(Handle, u32, LogFn, *mut c_void) -> i32,
    set_latency: unsafe extern "C" fn(Handle, Handle) -> i32,
    init_from_desc: unsafe extern "C" fn(Handle, HWND, *const DXGI_SWAP_CHAIN_DESC1, *const c_void, *mut c_void, *mut c_void, *const InitParams) -> i32,
    swap_chain_ptr: unsafe extern "C" fn(Handle, *const GUID, *mut *mut c_void) -> i32,
    properties: unsafe extern "C" fn(Handle, *mut Properties) -> i32,
    set_interpolated: unsafe extern "C" fn(Handle, u32) -> i32,
    set_enabled: unsafe extern "C" fn(Handle, u32) -> i32,
    tag_resource: unsafe extern "C" fn(Handle, *mut c_void, u32, *const ResourceData) -> i32,
    tag_constants: unsafe extern "C" fn(Handle, u32, *const FrameConstants) -> i32,
    set_present_id: unsafe extern "C" fn(Handle, u32) -> i32,
    last_status: unsafe extern "C" fn(Handle, *mut PresentStatus) -> i32,
    xell_create: unsafe extern "C" fn(*mut c_void, *mut Handle) -> i32,
    xell_sleep_mode: unsafe extern "C" fn(Handle, *const SleepParams) -> i32,
    xell_sleep: unsafe extern "C" fn(Handle, u32) -> i32,
    xell_marker: unsafe extern "C" fn(Handle, u32, u32) -> i32,
    /// `xefgSwapChainDestroy` and `xellDestroyContext` (XeSS SDK 3.0): the teardown a swap chain let go of mid-run
    /// needs ([`forget`]). Looked for, not required: without them Intel's swap chain stays for the run.
    destroy: Option<unsafe extern "C" fn(Handle) -> i32>,
    xell_destroy: Option<unsafe extern "C" fn(Handle) -> i32>,
}

static API: OnceLock<Result<Api, String>> = OnceLock::new();
static VERSION: OnceLock<String> = OnceLock::new();

/// The multiplier asked for now (the settings' `frame_generator = xess` and `frame_generation`: 2 to 4; else 0, off).
fn asked_now() -> u32 {
    super::generate::xess_asked()
}

/// Intel's libraries load (loaded the first time this is asked).
pub(super) fn loads() -> bool {
    api().is_some()
}

/// Intel's swap chain can be made and let go of while the game runs: its libraries load, with the SDK's teardown
/// (`xefgSwapChainDestroy`, `xellDestroyContext`). Loads them the first time it is asked.
pub(super) fn can_remake() -> bool {
    api().is_some_and(|api| api.destroy.is_some() && api.xell_destroy.is_some())
}

/// Intel's libraries were loaded, without the SDK's teardown: its swap chain is made only at a start (not loaded here).
pub(super) fn only_at_a_start() -> bool {
    matches!(API.get(), Some(Ok(api)) if api.destroy.is_none() || api.xell_destroy.is_none())
}

/// The most generated pictures to each of the engine's frames that Intel's swap chain makes (1: 2x): the menu's multiplier
/// is followed up to it ([`follow_count`]). Read without [`RUNNING`]'s lock, which the tagging thread holds while it asks what
/// is wanted.
pub(super) fn most_made() -> u32 {
    MOST_MADE.load(Relaxed).max(1)
}

static MOST_MADE: AtomicU32 = AtomicU32::new(1);

/// Why XeSS frame generation was asked and not made in this run.
static NOT_USED: OnceLock<String> = OnceLock::new();
/// Why the last making of Intel's swap chain failed, if it did (cleared when one is made).
static NOT_MADE: Mutex<Option<&'static str>> = Mutex::new(None);

/// Why it is not there in this run, once that is known: a reason for the run, else why the last making failed.
pub(crate) fn not_used() -> Option<&'static str> {
    NOT_USED.get().map(String::as_str).or_else(|| *NOT_MADE.lock().unwrap_or_else(|e| e.into_inner()))
}

/// Intel's swap chain presents now (made at the swap chain's creation, until [`forget`]). Read without [`RUNNING`]'s
/// lock: the presenting thread holds it through XeLL's wait ([`sleep`]), and other threads ask this each frame.
pub(crate) fn presents() -> bool {
    PRESENTS.load(Acquire)
}

static PRESENTS: AtomicBool = AtomicBool::new(false);

/// The frames shown to each of the title's while XeSS FG generates now (0: not generating).
static SHOWN_EACH: AtomicU32 = AtomicU32::new(0);
static GENERATED: AtomicU64 = AtomicU64::new(0);

/// For the overlay: XeSS FG's version and the multiplier while it generates.
pub(crate) fn status() -> Option<(String, u32)> {
    let each = SHOWN_EACH.load(Relaxed);
    (each > 1).then(|| (VERSION.get().cloned().unwrap_or_default(), each))
}

/// Where Intel's libraries are looked for: the folder `LARP_XESS_PATH` names, else `xess\` and `optiscaler\` beside the
/// program (as larp looks).
pub(super) fn folders() -> Vec<std::path::PathBuf> {
    if let Some(folder) = std::env::var("LARP_XESS_PATH").ok().map(|p| p.trim().to_owned()).filter(|p| !p.is_empty()) {
        return vec![std::path::PathBuf::from(folder.trim_end_matches(['\\', '/']))];
    }
    let program = std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.to_path_buf()));
    program.map(|p| vec![p.join("xess"), p.join("optiscaler")]).unwrap_or_default()
}

fn resolve_xess_dir() -> Result<std::path::PathBuf, String> {
    folders()
        .into_iter()
        .find(|folder| folder.join("libxess_fg.dll").is_file() && folder.join("libxell.dll").is_file())
        .ok_or_else(|| "no libxess_fg.dll and libxell.dll in xess\\ or optiscaler\\ beside the program, nor in the folder LARP_XESS_PATH names".to_owned())
}

fn load() -> Result<Api, String> {
    use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LOAD_WITH_ALTERED_SEARCH_PATH, LoadLibraryExW};
    if let Some(why) = crate::system::optiscaler::keeps_xess_off() {
        return Err(why.into());
    }
    let dir = resolve_xess_dir()?;
    let dir = dir.to_string_lossy();
    let open = |name: &str| -> Result<_, String> {
        let path = format!(r"{}\{name}", dir.trim_end_matches(['\\', '/']));
        let wide: Vec<u16> = path.encode_utf16().chain([0]).collect();
        // SAFETY: a terminated path.
        let module = unsafe { LoadLibraryExW(wide.as_ptr(), null_mut(), LOAD_WITH_ALTERED_SEARCH_PATH) };
        if module.is_null() { Err(format!("no {path}")) } else { Ok(module) }
    };
    let xell = open("libxell.dll")?;
    let fg = open("libxess_fg.dll")?;
    let find = |m, name: &CStr| -> Result<usize, String> {
        // SAFETY: a loaded module and a terminated name.
        unsafe { GetProcAddress(m, name.as_ptr().cast()) }.map(|f| f as usize).ok_or_else(|| format!("no {}", name.to_string_lossy()))
    };
    macro_rules! f {
        ($m:expr, $n:literal) => {
            // SAFETY: the SDK's export of the field's signature.
            unsafe { std::mem::transmute::<usize, _>(find($m, $n)?) }
        };
    }
    // An export the SDK may lack: none then.
    macro_rules! maybe {
        ($m:expr, $n:literal) => {
            // SAFETY: as above.
            find($m, $n).ok().map(|f| unsafe { std::mem::transmute::<usize, unsafe extern "C" fn(Handle) -> i32>(f) })
        };
    }
    let mut v = Version::default();
    let get_version: unsafe extern "C" fn(*mut Version) -> i32 = f!(fg, c"xefgSwapChainGetVersion");
    // SAFETY: room for the answer.
    if ok(unsafe { get_version(&mut v) }) {
        let _ = VERSION.set(format!("{}.{}.{}", v.major, v.minor, v.patch));
    }
    Ok(Api {
        create: f!(fg, c"xefgSwapChainD3D12CreateContext"),
        set_logging: f!(fg, c"xefgSwapChainSetLoggingCallback"),
        set_latency: f!(fg, c"xefgSwapChainSetLatencyReduction"),
        init_from_desc: f!(fg, c"xefgSwapChainD3D12InitFromSwapChainDesc"),
        swap_chain_ptr: f!(fg, c"xefgSwapChainD3D12GetSwapChainPtr"),
        properties: f!(fg, c"xefgSwapChainGetProperties"),
        set_interpolated: f!(fg, c"xefgSwapChainSetNumInterpolatedFrames"),
        set_enabled: f!(fg, c"xefgSwapChainSetEnabled"),
        tag_resource: f!(fg, c"xefgSwapChainD3D12TagFrameResource"),
        tag_constants: f!(fg, c"xefgSwapChainTagFrameConstants"),
        set_present_id: f!(fg, c"xefgSwapChainSetPresentId"),
        last_status: f!(fg, c"xefgSwapChainGetLastPresentStatus"),
        xell_create: f!(xell, c"xellD3D12CreateContext"),
        xell_sleep_mode: f!(xell, c"xellSetSleepMode"),
        xell_sleep: f!(xell, c"xellSleep"),
        xell_marker: f!(xell, c"xellAddMarkerData"),
        destroy: maybe!(fg, c"xefgSwapChainDestroy"),
        xell_destroy: maybe!(xell, c"xellDestroyContext"),
    })
}

fn api() -> Option<&'static Api> {
    match API.get_or_init(load) {
        Ok(api) => Some(api),
        Err(why) => {
            static SAID: AtomicBool = AtomicBool::new(false);
            if !SAID.swap(true, Relaxed) {
                tracing::warn!(why, "XeSS frame generation: not loaded; frames are presented as they are");
                let _ = NOT_USED.set(why.clone());
            }
            None
        }
    }
}

unsafe extern "C" fn log(message: *const c_char, level: u32, _: *mut c_void) {
    if message.is_null() {
        return;
    }
    // SAFETY: the SDK passes a terminated message for the call.
    let text = unsafe { CStr::from_ptr(message) }.to_string_lossy();
    if level >= 3 {
        tracing::warn!(%text, "XeSS frame generation");
    } else {
        tracing::info!(%text, "XeSS frame generation");
    }
}

/// The running context: XeSS FG's and XeLL's, the present id both carry, the flags it was made with.
struct Running {
    fg: Handle,
    xell: Handle,
    id: u32,
    flags: u32,
    enabled: bool,
    tagged: bool,
    /// The frame id last begun: given to `xellSleep`, then marked `XELL_SIMULATION_START` ([`sleep`]).
    slept: Option<u32>,
    /// The title's frame time told to Intel's generator ([`FrameTime`]).
    frame_time: FrameTime,
    meter: Meter,
    /// Frames in a row that had inputs (`LARP_XEFG_RESUME_FRAMES`).
    streak: u32,
    /// `id` is the number the frame is presented under, which came with it from its tick ([`carries`]).
    from_tick: bool,
    /// The multiplier it runs at, and the most this swap chain goes up to.
    multiplier: u32,
    most: u32,
    /// Made to lay a UI texture over each picture ([`UI_MODE_HUDLESS_UITEXTURE`]): every frame tagged has one.
    ui: bool,
}

/// Whether the interface and our panels go to Intel's swap chain as a UI texture of their own, laid over every picture it shows (made or
/// the title's), with the scene generated from the HUD-less colour: the default. `LARP_XEFG_UI=hudless` (also `0`, `off`): only the HUD-less
/// colour, Intel finding the interface where the back buffer differs from it, as before (what is half see-through over the scene, the F10
/// panel's ground and the title's bars, then moves with the scene in the pictures made). Read once; taken at the swap chain's making.
pub(super) fn ui_texture() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| ui_texture_of(std::env::var("LARP_XEFG_UI").ok().as_deref()))
}

fn ui_texture_of(value: Option<&str>) -> bool {
    !matches!(value.map(|v| v.trim().to_ascii_lowercase()).as_deref(), Some("hudless" | "0" | "off" | "false" | "no"))
}

/// The UI mode Intel's swap chain is made with: [`UI_MODE_HUDLESS_UITEXTURE`] with the UI texture, else [`UI_MODE_BACKBUFFER_HUDLESS`].
fn ui_mode(ui: bool) -> u32 {
    if ui { UI_MODE_HUDLESS_UITEXTURE } else { UI_MODE_BACKBUFFER_HUDLESS }
}

/// The line at the swap chain's making that says how the interface is kept out of the pictures made.
fn ui_line(ui: bool) -> &'static str {
    if ui {
        "UI kept out by the HUD-less colour and a UI texture of the interface and our panels, laid over every picture shown (LARP_XEFG_UI=hudless: the HUD-less colour alone)"
    } else {
        "UI kept out by the HUD-less colour alone, found where the back buffer differs from it (LARP_XEFG_UI=hudless); what is half see-through moves with the scene"
    }
}

/// The frame times the generator is told, in milliseconds: shorter ones are held to the low end, and a gap past the
/// high end (a loading screen, a pause, a window drag) starts the estimate anew rather than counting as a frame.
const FRAME_TIME_MS: std::ops::RangeInclusive<f32> = 1.0..=250.0;
/// The share of a new frame time taken into the estimate (one eighth: about the last eight frames).
const FRAME_TIME_WEIGHT: f32 = 0.125;
/// A frame time counts no further than this factor from the estimate: one 40 ms streaming hitch at a steady 26 ms
/// moves the estimate by under 1 ms, and a lasting change of rate still moves it by up to about 3% a frame.
const FRAME_TIME_SPREAD: f32 = 1.25;

/// A smoothed frame time that a single long or short frame cannot throw off: `frameRenderTime`, which Intel's guide
/// defines as the frame time in milliseconds and which XeSS FG uses on other vendors' cards to check presentation
/// pacing (it was 0). From tequila 5652dfb10e (`pacing.rs` `FrameTime`, GPL-3.0).
#[derive(Clone, Copy, Debug, Default)]
struct FrameTime {
    last: Option<std::time::Instant>,
    /// 0: not known yet.
    smoothed_ms: f32,
}

impl FrameTime {
    /// A frame is tagged at `now` (once a frame, at the same point of each): the smoothed time of the frames before
    /// it in milliseconds, within [`FRAME_TIME_MS`], or 0 while not known (the first frame, the first after a gap).
    fn tick(&mut self, now: std::time::Instant) -> f32 {
        let Some(last) = self.last.replace(now) else {
            return 0.0;
        };
        let ms = now.saturating_duration_since(last).as_secs_f32() * 1000.0;
        if ms > *FRAME_TIME_MS.end() {
            self.smoothed_ms = 0.0;
            return 0.0;
        }
        let ms = ms.max(*FRAME_TIME_MS.start());
        self.smoothed_ms = if self.smoothed_ms == 0.0 {
            ms
        } else {
            let held = ms.clamp(self.smoothed_ms / FRAME_TIME_SPREAD, self.smoothed_ms * FRAME_TIME_SPREAD);
            (self.smoothed_ms + FRAME_TIME_WEIGHT * (held - self.smoothed_ms))
                .clamp(*FRAME_TIME_MS.start(), *FRAME_TIME_MS.end())
        };
        self.smoothed_ms
    }
}

/// The last 5 s of Intel's swap chain as the meter's line said it, for the panels (F9): presents and pictures shown a second, the longest
/// time between presents and how many were over 50 and 100 ms, frames without inputs, pauses, and XeLL's mean and longest wait (ms).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[allow(dead_code, reason = "read by the panels (F9)")]
pub(crate) struct MeterFigures {
    pub(crate) presents_a_second: f64,
    pub(crate) shown_a_second: f64,
    pub(crate) longest_ms: f32,
    pub(crate) over_50: u32,
    pub(crate) over_100: u32,
    pub(crate) without_inputs: u32,
    pub(crate) paused: u32,
    pub(crate) xell_wait_ms: f64,
    pub(crate) xell_longest_ms: f32,
}

static METER: Mutex<Option<MeterFigures>> = Mutex::new(None);

/// [`MeterFigures`] of the last 5 s, while Intel's swap chain presents.
#[allow(dead_code, reason = "for the panels (F9)")]
pub(crate) fn meter() -> Option<MeterFigures> {
    if !presents() {
        return None;
    }
    *METER.lock().unwrap_or_else(|e| e.into_inner())
}

/// What a log line every 5 s says of the presents through Intel's swap chain: the times between them, the pictures
/// shown, XeLL's waits, and the frames generation paused for (no inputs, or switched off and on again).
struct Meter {
    start: std::time::Instant,
    last: Option<std::time::Instant>,
    presents: u32,
    shown: u64,
    longest_ms: f32,
    over_50: u32,
    over_100: u32,
    untagged: u32,
    pauses: u32,
    sleep_ms: f64,
    sleep_longest_ms: f32,
}

impl Meter {
    fn new() -> Meter {
        Meter {
            start: std::time::Instant::now(),
            last: None,
            presents: 0,
            shown: 0,
            longest_ms: 0.0,
            over_50: 0,
            over_100: 0,
            untagged: 0,
            pauses: 0,
            sleep_ms: 0.0,
            sleep_longest_ms: 0.0,
        }
    }

    fn presented(&mut self, shown: u32) {
        let now = std::time::Instant::now();
        if let Some(last) = self.last {
            let ms = now.duration_since(last).as_secs_f32() * 1000.0;
            self.longest_ms = self.longest_ms.max(ms);
            self.over_50 += u32::from(ms > 50.0);
            self.over_100 += u32::from(ms > 100.0);
        }
        self.last = Some(now);
        self.presents += 1;
        self.shown += u64::from(shown.max(1));
        let secs = now.duration_since(self.start).as_secs_f64();
        if secs >= 5.0 {
            *METER.lock().unwrap_or_else(|e| e.into_inner()) = Some(MeterFigures {
                presents_a_second: f64::from(self.presents) / secs,
                shown_a_second: self.shown as f64 / secs,
                longest_ms: self.longest_ms,
                over_50: self.over_50,
                over_100: self.over_100,
                without_inputs: self.untagged,
                paused: self.pauses,
                xell_wait_ms: self.sleep_ms / f64::from(self.presents.max(1)),
                xell_longest_ms: self.sleep_longest_ms,
            });
            tracing::info!(
                "XeSS frame generation: {:.1} presents a second, {:.1} pictures shown; between presents longest {:.1} ms, {} over 50 ms, {} over 100 ms; {} without inputs, {} paused; XeLL waited {:.1} ms a present, longest {:.1}",
                f64::from(self.presents) / secs,
                self.shown as f64 / secs,
                self.longest_ms,
                self.over_50,
                self.over_100,
                self.untagged,
                self.pauses,
                self.sleep_ms / f64::from(self.presents.max(1)),
                self.sleep_longest_ms,
            );
            let last = self.last;
            *self = Meter::new();
            self.last = last;
        }
    }
}

// SAFETY: used under the presenter's lock, one thread at a time.
unsafe impl Send for Running {}

static RUNNING: Mutex<Option<Running>> = Mutex::new(None);

fn held() -> std::sync::MutexGuard<'static, Option<Running>> {
    RUNNING.lock().unwrap_or_else(|e| e.into_inner())
}

/// Whether the frame last tagged ([`tag`]) was given to Intel's generator with generation on: its
/// swap chain's present makes the generated picture (the frame generation counters' outcome of a present, [`super::fgskip`]).
pub(crate) fn tagged() -> bool {
    held().as_ref().is_some_and(|r| r.tagged && r.enabled)
}

/// Intel's proxy swap chain for `hwnd` in place of a plain one, for XeSS FG asked for now (at the start, or chosen while the
/// game runs: [`super::fgswitch`]); `None` (asked for or not) leaves the plain one to the caller. Depth inverted, motion vectors
/// at render size without jitter: the title's; a frame of another kind is presented without generation.
pub(super) fn swap_chain(
    factory: &IDXGIFactory2,
    device: &ID3D12Device,
    queue: &ID3D12CommandQueue,
    hwnd: HWND,
    desc: &DXGI_SWAP_CHAIN_DESC1,
) -> Option<IDXGISwapChain3> {
    let asked = asked_now();
    if asked == 0 {
        return None;
    }
    let api = api()?;
    let made = make(api, factory, device, queue, hwnd, desc, asked);
    *NOT_MADE.lock().unwrap_or_else(|e| e.into_inner()) = made.as_ref().err().copied();
    made.ok()
}

/// [`swap_chain`]'s making, for `asked`; what failed, if it did, with what was made of it released.
fn make(
    api: &Api,
    factory: &IDXGIFactory2,
    device: &ID3D12Device,
    queue: &ID3D12CommandQueue,
    hwnd: HWND,
    desc: &DXGI_SWAP_CHAIN_DESC1,
    asked: u32,
) -> Result<IDXGISwapChain3, &'static str> {
    // Not one context of a failed making is kept (they were not released before, the making being once a run).
    let fail = |fg: Handle, xell: Handle, why: &'static str| -> Result<IDXGISwapChain3, &'static str> {
        destroy(api, fg, xell);
        Err(why)
    };
    let mut xell = null_mut();
    // SAFETY: the host device and room for the handle.
    if !ok(unsafe { (api.xell_create)(device.as_raw(), &mut xell) }) || xell.is_null() {
        tracing::warn!("XeSS frame generation: XeLL could not be made; presenting without it");
        return fail(null_mut(), xell, "XeLL could not be made");
    }
    // SAFETY: a made XeLL context. Latency reduction on (`bLowLatencyMode`, bit 0): Intel's swap chain generates
    // nothing while it is off ("Frame generation will be disabled if XeLL is not initialized and enabled",
    // xess_fg_developer_guide); each frame id is first given to `xellSleep` ([`sleep`]).
    unsafe { (api.xell_sleep_mode)(xell, &SleepParams { minimum_interval_us: 0, bits: 1 }) };
    let mut fg = null_mut();
    // SAFETY: as above.
    if !ok(unsafe { (api.create)(device.as_raw(), &mut fg) }) || fg.is_null() {
        tracing::warn!("XeSS frame generation: not supported on this device; presenting without it");
        return fail(fg, xell, "not supported on this device");
    }
    let flags = INIT_INVERTED_DEPTH;
    let params = InitParams {
        application_swap_chain: null_mut(),
        init_flags: flags,
        // The most the card offers (a fixed number past it is refused: "invalid argument" off Intel cards, which
        // offer one); the multiplier asked is set below within it.
        max_interpolated_frames: u32::MAX,
        creation_node_mask: 0,
        visible_node_mask: 0,
        temp_buffer_heap: null_mut(),
        buffer_heap_offset: 0,
        temp_texture_heap: null_mut(),
        texture_heap_offset: 0,
        pipeline_library: null_mut(),
        ui_mode: ui_mode(ui_texture()),
    };
    let mut chain = null_mut();
    // SAFETY: live handles; the description, factory and queue outlive the call.
    let code = unsafe {
        (api.set_logging)(fg, LOG_WARNING, log, null_mut());
        (api.set_latency)(fg, xell);
        let code = (api.init_from_desc)(fg, hwnd, desc, null(), queue.as_raw(), factory.as_raw(), &params);
        if ok(code) { (api.swap_chain_ptr)(fg, &IDXGISwapChain4::IID, &mut chain) } else { code }
    };
    if !ok(code) || chain.is_null() {
        tracing::warn!(code, "XeSS frame generation: its swap chain could not be made; presenting without it");
        return fail(fg, xell, "its swap chain could not be made");
    }
    let mut props = Properties::default();
    // SAFETY: a made context and room for the answer.
    unsafe { (api.properties)(fg, &mut props) };
    let interpolated = (asked - 1).min(props.max_supported_interpolations.max(1));
    let most = props.max_supported_interpolations.saturating_add(1);
    let actual = interpolated.saturating_add(1);
    if asked > most {
        tracing::warn!(
            asked,
            most,
            "XeSS frame generation: requested {}x, but Intel libxess_fg caps non-Intel GPUs at {}x (3x/4x require Intel Arc); running at {}x",
            asked,
            most,
            actual,
        );
    }
    // SAFETY: as above.
    unsafe { (api.set_interpolated)(fg, interpolated) };
    // SAFETY: the SDK hands out an IDXGISwapChain4 with a reference for us.
    let swap_chain: IDXGISwapChain3 = match unsafe { IDXGISwapChain4::from_raw(chain) }.cast() {
        Ok(sc) => sc,
        Err(e) => {
            tracing::warn!(error = %e, "XeSS frame generation: swap chain did not cast to IDXGISwapChain3; presenting without it");
            return fail(fg, xell, "its swap chain is not an IDXGISwapChain3");
        }
    };
    tracing::info!(
        version = VERSION.get().map_or("?", String::as_str),
        asked,
        most = props.max_supported_interpolations.saturating_add(1),
        multiplier = interpolated.saturating_add(1),
        "XeSS frame generation: its swap chain presents"
    );
    let ui = ui_texture();
    tracing::info!("XeSS frame generation: {}", ui_line(ui));
    let old = held().replace(Running {
        fg,
        xell,
        id: 0,
        flags,
        enabled: false,
        tagged: false,
        slept: None,
        frame_time: FrameTime::default(),
        meter: Meter::new(),
        streak: 0,
        from_tick: false,
        multiplier: interpolated.saturating_add(1),
        most: props.max_supported_interpolations.max(1).saturating_add(1),
        ui,
    });
    XELL.store(xell, Release);
    MOST_MADE.store(props.max_supported_interpolations.max(1), Relaxed);
    if let Some(old) = old {
        // Made again over one not let go of (its window destroyed with an SDK without the teardown).
        destroy(api, old.fg, old.xell);
    }
    SHOWN_EACH.store(0, Relaxed);
    PRESENTS.store(true, Release);
    Ok(swap_chain)
}

/// Releases XeSS FG's context `fg` and XeLL's `xell` (either null: none), XeSS FG's first since it was told of
/// XeLL's (`xefgSwapChainSetLatencyReduction`). Where the SDK has no teardown they stay, as before.
fn destroy(api: &Api, fg: Handle, xell: Handle) {
    if !fg.is_null()
        && let Some(destroy) = api.destroy
    {
        // SAFETY: a context the SDK made; every reference of ours to its swap chain was let go of first ([`forget`]).
        let code = unsafe { destroy(fg) };
        if !ok(code) {
            tracing::warn!(code, "XeSS frame generation: its context could not be destroyed");
        }
    }
    if !xell.is_null()
        && let Some(destroy) = api.xell_destroy
    {
        // SAFETY: a context the SDK made, no longer named by a XeSS FG context.
        let code = unsafe { destroy(xell) };
        if !ok(code) {
            tracing::warn!(code, "XeSS frame generation: XeLL's context could not be destroyed");
        }
    }
}

/// Intel's swap chain is let go of (the window's buffers go: the run ends, or the device is lost), after every
/// reference of ours to it and the card's work on it: XeSS FG's context goes, then XeLL's, and [`presents`] is false
/// from here on. Nothing when it does not present. Where the SDK has no teardown the contexts stay.
pub(crate) fn forget() {
    let Some(r) = held().take() else { return };
    PRESENTS.store(false, Release);
    XELL.store(null_mut(), Release);
    SHOWN_EACH.store(0, Relaxed);
    if let Some(api) = api() {
        destroy(api, r.fg, r.xell);
        tracing::info!(
            released = api.destroy.is_some() && api.xell_destroy.is_some(),
            "XeSS frame generation: Intel's swap chain let go of; its context and XeLL's released"
        );
    }
}

fn flat(m: [[f32; 4]; 4]) -> [f32; 16] {
    let mut out = [0.0; 16];
    for (i, row) in m.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(row);
    }
    out
}

const IDENTITY: [f32; 16] = [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0];

/// A frame's inputs, as Intel's generator is given them ([`Input::of`]).
pub(super) struct Input {
    depth: ID3D12Resource,
    vectors: ID3D12Resource,
    vectors_size: [u32; 2],
    vectors_scale: [f32; 2],
    jitter: [f32; 2],
    reset: bool,
    depth_inverted: bool,
    vectors_jittered: bool,
    vectors_at_output: bool,
    /// The world-to-camera and camera-to-clip matrices, where the engine's camera was read.
    camera: Option<([[f32; 4]; 4], [[f32; 4]; 4])>,
    /// The share of the copies: kept with the list that tags them.
    hold: Box<dyn std::any::Any + Send>,
}

impl Input {
    /// What [`super::generate::copied`] gathered of the frame shown now; none where the parts used are not within the copies.
    pub(super) fn of(i: super::generate::Inputs) -> Option<Input> {
        let s = i.said;
        for (size, (width, height, _)) in [s.render, s.vectors_size].into_iter().zip(i.copies.of) {
            if size.contains(&0) || u64::from(size[0]) > width || size[1] > height {
                return None;
            }
        }
        let camera = i.view.map(|v| (super::generate::single(&v.from_world), super::generate::single(&v.to_clip)));
        Some(Input {
            depth: i.copies.depth.clone(),
            vectors: i.copies.vectors.clone(),
            vectors_size: s.vectors_size,
            vectors_scale: s.vectors_scale,
            jitter: s.jitter,
            reset: s.reset,
            depth_inverted: s.inverted,
            vectors_jittered: s.vectors_jittered,
            // (The engine names the movements' size: the screen's where they are at its size.)
            vectors_at_output: s.vectors_size != s.render,
            camera,
            hold: Box::new(i.copies),
        })
    }
}

/// Tags the frame about to be presented, on `list` (the one that draws it into the window's buffer): its depth and
/// movements (`input`), `hudless` (the window's picture before the interface and our panels are laid over it, in its
/// state, of the window's `size`), `ui` (the interface and our panels alone, with how much they cover in alpha, in its
/// state, of the same size: wanted where the swap chain was made for it, [`ui_texture`]) and constants. Without inputs (no call of the upscaler this frame: a menu, a film, a
/// load), without the picture, or with another generator chosen since the start, generation pauses.
///
/// Returns a hold of the depth and movement copies tagged: the caller keeps it with the list until it has run. Intel's
/// swap chain records its reads of them into `list` (valid only now), and the copies' other holders may let go of them
/// before this list runs. Without this hold the card could read freed memory.
#[must_use]
pub(super) fn tag(
    list: &ID3D12GraphicsCommandList7,
    hudless: Option<(&ID3D12Resource, D3D12_RESOURCE_STATES)>,
    ui: Option<(&ID3D12Resource, D3D12_RESOURCE_STATES)>,
    size: [u32; 2],
    input: Option<Input>,
) -> Option<Box<dyn std::any::Any + Send>> {
    let mut running = held();
    let r = running.as_mut()?;
    let api = api()?;
    settle(r);
    let id = r.id;
    if !r.from_tick {
        // Normally begun right after the present before it ([`after_present`]); the first frame begins here.
        sleep(api, r);
        // SAFETY: a live XeLL context; markers of the frame's id. The simulation started when the frame began
        // ([`sleep`]), so XeLL sees the frame's whole time on the CPU (tequila 5652dfb10e).
        unsafe {
            for marker in [XELL_SIMULATION_END, XELL_RENDERSUBMIT_START] {
                (api.xell_marker)(r.xell, id, marker);
            }
        }
    }
    follow_count(api, r);
    // Every frame, whether it generates or not, so the time stays the title's rate across pauses.
    let frame_ms = r.frame_time.tick(std::time::Instant::now());
    r.tagged = false;
    let wanted = super::generate::xess_wanted();
    if hudless.is_none() && input.is_some() && wanted {
        // Why a run shows no generated frames: said once, since the meter's "without inputs" does not tell.
        static SAID: AtomicBool = AtomicBool::new(false);
        if !SAID.swap(true, Relaxed) {
            tracing::warn!(
                "XeSS frame generation: there is no picture without the interface for this window; no frames are generated (said once)"
            );
        }
    }
    // (Made for the UI texture, a frame without one is not generated: Intel's mode wants it.)
    let ui = if r.ui { ui.map(Some) } else { Some(None) };
    if ui.is_none() && hudless.is_some() && input.is_some() && wanted {
        static SAID: AtomicBool = AtomicBool::new(false);
        if !SAID.swap(true, Relaxed) {
            tracing::warn!("XeSS frame generation: there is no UI texture for this window; no frames are generated (said once)");
        }
    }
    let (Some(input), Some((hudless, hudless_state)), Some(ui), true) = (input, hudless, ui, wanted) else {
        r.streak = 0;
        r.meter.untagged += 1;
        set_enabled(api, r, false);
        return None;
    };
    // `LARP_XEFG_RESUME_FRAMES=<n>` (port of Clancy v2.0.1 abc818f1, 0bfdc392): after frames without inputs
    // generation is on again only after `n` frames in a row with inputs; it is switched on before they
    // are tagged, and nothing is tagged while it is off.
    r.streak = r.streak.saturating_add(1);
    if let Some(n) = resume_frames()
        && !r.enabled
    {
        if r.streak < n {
            r.meter.untagged += 1;
            return None;
        }
        set_enabled(api, r, true);
    }
    let want = (if input.depth_inverted { INIT_INVERTED_DEPTH } else { 0 })
        | (if input.vectors_jittered { INIT_JITTERED_MV } else { 0 })
        | (if input.vectors_at_output { INIT_HIGH_RES_MV } else { 0 });
    if want != r.flags {
        static SAID: AtomicBool = AtomicBool::new(false);
        if !SAID.swap(true, Relaxed) {
            tracing::warn!(made = r.flags, frame = want, "XeSS frame generation: the frame's motion vectors or depth are of another kind; presented as they are (said once)");
        }
        set_enabled(api, r, false);
        return None;
    }
    let tag = |kind: u32, res: &ID3D12Resource, size: [u32; 2], state: D3D12_RESOURCE_STATES| ResourceData {
        kind,
        validity: RV_ONLY_NOW,
        base: [0, 0],
        size,
        resource: res.as_raw(),
        incoming_state: state.0,
    };
    // (Our copies are at home between lists: in the common layout.)
    let rest = D3D12_RESOURCE_STATE_COMMON;
    let (view, projection) = input.camera.map_or((IDENTITY, IDENTITY), |(v, p)| (flat(v), flat(p)));
    let constants = FrameConstants {
        view,
        projection,
        jitter: input.jitter,
        motion_scale: input.vectors_scale,
        reset_history: u32::from(input.reset || !r.enabled),
        frame_render_time: frame_ms,
    };
    let raw = list.as_raw();
    // SAFETY: a live context and an open list; the resources live until the list has run (the frame's copies are
    // kept by the next frame's dispatch only after this present).
    let code = unsafe {
        let mut code = (api.tag_resource)(r.fg, raw, id, &tag(RES_DEPTH, &input.depth, input.vectors_size, rest));
        if ok(code) {
            code = (api.tag_resource)(r.fg, raw, id, &tag(RES_MOTION_VECTOR, &input.vectors, input.vectors_size, rest));
        }
        if ok(code) {
            code = (api.tag_resource)(r.fg, raw, id, &tag(RES_HUDLESS_COLOR, hudless, size, hudless_state));
        }
        if ok(code)
            && let Some((ui, ui_state)) = ui
        {
            code = (api.tag_resource)(r.fg, raw, id, &tag(RES_UI, ui, size, ui_state));
        }
        if ok(code) {
            code = (api.tag_constants)(r.fg, id, &constants);
        }
        code
    };
    if !ok(code) {
        static SAID: AtomicBool = AtomicBool::new(false);
        if !SAID.swap(true, Relaxed) {
            tracing::warn!(code, "XeSS frame generation: a frame could not be tagged; presented as it is (said once)");
        }
        set_enabled(api, r, false);
        // Some may have been tagged (recorded into the list) before the failure.
        return Some(Box::new(([input.depth, input.vectors], input.hold)));
    }
    r.tagged = true;
    set_enabled(api, r, true);
    Some(Box::new(([input.depth, input.vectors], input.hold)))
}

/// The menu's multiplier (2x to 4x) is followed live, up to the most the swap chain was made for (the card's): another multiplier is given to Intel's swap chain with generation off for the
/// change, so the next frame tagged starts without history (it may make another model ready: a hitch, once). On a card
/// that makes one picture, 3x and 4x stay 2x, and the menu says so ([`most_made`]).
fn follow_count(api: &Api, r: &mut Running) {
    let want = asked_now();
    if want == 0 {
        return;
    }
    let multiplier = multiplier_for(want, r.most);
    if multiplier != r.multiplier {
        set_enabled(api, r, false);
        // SAFETY: a live context, on the presenting thread that made the swap chain's last call.
        let code = unsafe { (api.set_interpolated)(r.fg, multiplier - 1) };
        if ok(code) {
            tracing::info!(from = r.multiplier, multiplier, asked = want, "XeSS frame generation: another multiplier from the menu");
        } else {
            tracing::warn!(code, from = r.multiplier, multiplier, "XeSS frame generation: another multiplier was refused");
        }
        // Not asked again at each frame either way.
        r.multiplier = multiplier;
    }
}

/// The multiplier Intel's swap chain runs at for `want` asked (2 to 4), within the most it was made for.
fn multiplier_for(want: u32, most: u32) -> u32 {
    want.clamp(2, most.max(2))
}

/// The frame of `r.id` begins, once per id: XeLL's wait (the first XeLL call with a new id while latency reduction
/// is on), then `XELL_SIMULATION_START`, the first marker of a frame. Normally right after the present before it
/// ([`after_present`]); the first frame begins at its tagging ([`tag`]).
fn sleep(api: &Api, r: &mut Running) {
    if r.slept != Some(r.id) {
        let started = std::time::Instant::now();
        // SAFETY: a live XeLL context.
        unsafe { (api.xell_sleep)(r.xell, r.id) };
        let ms = started.elapsed().as_secs_f32() * 1000.0;
        r.meter.sleep_ms += f64::from(ms);
        r.meter.sleep_longest_ms = r.meter.sleep_longest_ms.max(ms);
        r.slept = Some(r.id);
        // SAFETY: as above; the wait for this id has returned.
        unsafe { (api.xell_marker)(r.xell, r.id, XELL_SIMULATION_START) };
    }
}

fn set_enabled(api: &Api, r: &mut Running, on: bool) {
    if r.enabled != on {
        // SAFETY: a live context.
        unsafe { (api.set_enabled)(r.fg, u32::from(on)) };
        r.enabled = on;
        if !on {
            r.meter.pauses += 1;
            SHOWN_EACH.store(0, Relaxed);
        }
    }
}

// ---- XeLL at the game tick (`LARP_XELL_TICK`, the `xell_tick` row) ----
// Port of the XeLL placement of Clancy v2.0.1 (950e4c15): XeLL's wait and markers at the title's game tick, its
// submission and its present, by the number the frame is presented under, where Reflex's are ([`super::reflex`]);
// Reflex is off meanwhile. Without it they all come at the present, after the frame's input was read.

/// What the settings asked: 0 not told (at the game tick, as larp's daily has it), 1 at the present, 2 at the game tick.
static XELL_TICK: AtomicU8 = AtomicU8::new(0);
/// XeLL's waits before the game tick were far too long several times in a row ([`untick`]): everything at the present.
static GAVE_UP: AtomicBool = AtomicBool::new(false);
/// XeLL's context, for the update thread's wait and the markers outside the presenting thread's lock.
static XELL: AtomicPtr<c_void> = AtomicPtr::new(null_mut());

/// The settings' `xell_tick` row (`None`: at the game tick), live: taken at the next game tick.
pub(crate) fn set_xell_tick(on: Option<bool>) {
    XELL_TICK.store(match on { None => 0, Some(false) => 1, Some(true) => 2 }, Relaxed);
    GAVE_UP.store(false, Relaxed);
}

/// `LARP_XELL_TICK` as it is set (it wins over the row): `None` where it is not.
fn parse_tick(value: Option<&str>) -> Option<bool> {
    let v = value?.trim().to_ascii_lowercase();
    match v.as_str() {
        "1" | "on" | "true" | "yes" | "tick" => Some(true),
        "0" | "off" | "false" | "no" | "present" => Some(false),
        _ => None,
    }
}

/// At the game tick: `LARP_XELL_TICK` if set, else the row (at the tick unless it says at the present).
fn tick_of(env: Option<bool>, row: u8) -> bool {
    env.unwrap_or(row != 1)
}

fn tick_wanted() -> bool {
    if GAVE_UP.load(Relaxed) {
        return false;
    }
    static ENV: OnceLock<Option<bool>> = OnceLock::new();
    tick_of(*ENV.get_or_init(|| parse_tick(std::env::var("LARP_XELL_TICK").ok().as_deref())), XELL_TICK.load(Relaxed))
}

/// XeLL gets its wait and markers from the title's tick, submission and present (Intel's swap chain presents and
/// the row is on), and Reflex is off.
pub(crate) fn carries() -> bool {
    PRESENTS.load(Acquire) && tick_wanted()
}

/// XeLL's waits before the tick were far too long several times in a row: everything at the present from here on
/// (until the row is set again).
pub(crate) fn untick() {
    GAVE_UP.store(true, Relaxed);
}

/// Frames begun lately: the number and whether at a tick.
fn begun() -> std::sync::MutexGuard<'static, [(u64, bool); 16]> {
    static BEGUN: Mutex<[(u64, bool); 16]> = Mutex::new([(0, false); 16]);
    BEGUN.lock().unwrap_or_else(|e| e.into_inner())
}

/// `frame` begins now, at the title's tick or (`tick` false) with none of its own.
pub(crate) fn begins(frame: u64, tick: bool) {
    begun()[frame as usize % 16] = (frame, tick);
}

pub(crate) fn has_begun(frame: u64) -> bool {
    begun()[frame as usize % 16].0 == frame
}

/// XeLL's wait before `frame`'s tick; the microseconds it took (`None`: not there).
pub(crate) fn sleep_before(frame: u64) -> Option<u64> {
    let api = api()?;
    if !PRESENTS.load(Acquire) {
        return None;
    }
    let xell = XELL.load(Acquire);
    if xell.is_null() {
        return None;
    }
    let before = std::time::Instant::now();
    // SAFETY: XeLL's live context (released only after [`PRESENTS`] is false and the host's work is done).
    unsafe { (api.xell_sleep)(xell, frame as u32) };
    Some(u64::try_from(before.elapsed().as_micros()).unwrap_or(u64::MAX))
}

/// XeLL's marker `kind` ([`super::reflex`]'s numbers are XeLL's) of `frame`.
pub(crate) fn marker(frame: u64, kind: u32) {
    let xell = XELL.load(Acquire);
    if xell.is_null() || !PRESENTS.load(Acquire) {
        return;
    }
    let Some(api) = api() else { return };
    // SAFETY: as in [`sleep_before`].
    unsafe { (api.xell_marker)(xell, frame as u32, kind) };
}

/// The frame being presented takes the number it was given at its tick, with XeLL at the tick.
fn settle(r: &mut Running) {
    if carries() {
        let frame = super::reflex::presenting();
        if frame != 0 {
            r.id = frame as u32;
        }
        r.from_tick = true;
    } else {
        r.from_tick = false;
    }
}

/// `LARP_XEFG_RESUME_FRAMES=<n>` (1 to 60; unset: generation is on again at the first frame with inputs, as
/// before): the frames in a row with inputs that follow a pause before generation starts again.
fn resume_frames() -> Option<u32> {
    static N: std::sync::OnceLock<Option<u32>> = std::sync::OnceLock::new();
    *N.get_or_init(|| {
        let n = std::env::var("LARP_XEFG_RESUME_FRAMES").ok().and_then(|v| v.trim().parse::<u32>().ok()).filter(|&n| n > 0).map(|n| n.min(60));
        if let Some(n) = n {
            tracing::info!(n, "XeSS frame generation: on again after this many frames in a row with inputs (LARP_XEFG_RESUME_FRAMES)");
        }
        n
    })
}

/// Right before the present call: the frame's id handed to the swap chain.
pub(crate) fn before_present() {
    let mut running = held();
    // Not running: nothing to load (the loader's "not loaded" line is for a run that asked).
    let Some(r) = running.as_mut() else { return };
    let Some(api) = api() else { return };
    settle(r);
    // SAFETY: live contexts.
    unsafe {
        if !r.from_tick {
            (api.xell_marker)(r.xell, r.id, XELL_RENDERSUBMIT_END);
        }
        (api.set_present_id)(r.fg, r.id);
        if !r.from_tick {
            (api.xell_marker)(r.xell, r.id, XELL_PRESENT_START);
        }
    }
}

/// Right after the present call: what the present showed.
pub(crate) fn after_present() {
    let mut running = held();
    let Some(r) = running.as_mut() else { return };
    let Some(api) = api() else { return };
    let mut status = PresentStatus::default();
    // SAFETY: live contexts and room for the answer.
    let code = unsafe {
        if !r.from_tick {
            (api.xell_marker)(r.xell, r.id, XELL_PRESENT_END);
        }
        (api.last_status)(r.fg, &mut status)
    };
    if !r.from_tick {
        r.id = r.id.wrapping_add(1);
    }
    // What was due of this present: the multiplier where the frame was tagged with generation on, else the engine's own alone.
    let due = if r.enabled && r.tagged { r.multiplier } else { 1 };
    match super::fgskip::receipt_of(if ok(code) { status.frames_presented } else { 0 }, due) {
        Some((real, generated, dropped)) => {
            super::fgskip::shown(real, generated);
            super::fgskip::dropped(dropped);
        }
        None => super::fgskip::no_receipt(),
    }
    if !ok(code) {
        // No status for this present: nothing known to be generated (the overlay stops
        // showing a multiplier) and nothing counted from an unwritten answer (vodka 6c9ab454a4).
        SHOWN_EACH.store(0, Relaxed);
        if !r.from_tick {
            sleep(api, r);
        }
        return;
    }
    r.meter.presented(status.frames_presented);
    // The next frame starts here on the presenting thread: XeLL's wait for it (with `LARP_XELL_TICK`, at its tick).
    if !r.from_tick {
        sleep(api, r);
    }
    if r.enabled && status.frame_gen_result < 0 {
        // Said for the first few: generation is enabled again at the next tagged frame, so a lasting failure would
        // otherwise say it every other frame.
        static SAID: AtomicU32 = AtomicU32::new(0);
        if SAID.fetch_add(1, Relaxed) < 20 {
            tracing::warn!(result = status.frame_gen_result, "XeSS frame generation: generating failed; paused for this frame");
        }
        set_enabled(api, r, false);
        return;
    }
    if status.frames_presented > 1 {
        if GENERATED.fetch_add(u64::from(status.frames_presented - 1), Relaxed) == 0 {
            tracing::info!(shown = status.frames_presented, "XeSS frame generation: generating");
        }
        SHOWN_EACH.store(status.frames_presented, Relaxed);
    }
}

#[cfg(test)]
mod frame_time_tests {
    use super::*;
    use std::time::{Duration, Instant};

    #[test]
    fn the_frame_time_shrugs_off_one_hitch_and_follows_a_lasting_change() {
        let ms = |v: f32| Duration::from_secs_f32(v / 1000.0);
        let mut at = Instant::now();
        let mut t = FrameTime::default();
        // The first frame has no frame before it.
        assert_eq!(t.tick(at), 0.0);
        let mut step = |t: &mut FrameTime, v: f32| {
            at += ms(v);
            t.tick(at)
        };
        for _ in 0..30 {
            step(&mut t, 25.8);
        }
        let steady = step(&mut t, 25.8);
        assert!((steady - 25.8).abs() < 0.01, "{steady}");
        // One 40 ms streaming frame: under 1 ms off.
        let hitch = step(&mut t, 40.0);
        assert!((hitch - steady).abs() < 1.0, "{hitch}");
        // A lasting change to 33.3 ms is followed within some forty frames.
        let mut now = 0.0;
        for _ in 0..40 {
            now = step(&mut t, 33.3);
        }
        assert!((now - 33.3).abs() < 0.5, "{now}");
        // A gap past 250 ms (a loading screen) starts anew.
        assert_eq!(step(&mut t, 400.0), 0.0);
        assert!((step(&mut t, 16.7) - 16.7).abs() < 0.01);
        // Shorter than the low end: held to it.
        let mut fast = FrameTime::default();
        let start = Instant::now();
        fast.tick(start);
        assert_eq!(fast.tick(start), *FRAME_TIME_MS.start());
    }
}

#[cfg(test)]
mod tick_tests {
    #[test]
    fn xell_is_at_the_tick_unless_asked_otherwise_and_the_variable_wins() {
        use super::{parse_tick, tick_of};
        assert_eq!([None, Some(" 1 "), Some("tick"), Some("0"), Some("present"), Some("maybe")].map(parse_tick), [None, Some(true), Some(true), Some(false), Some(false), None]);
        assert!(tick_of(None, 0), "not told: at the tick");
        assert!(!tick_of(None, 1) && tick_of(None, 2));
        assert!(!tick_of(Some(false), 2) && tick_of(Some(true), 1));
    }
}

#[cfg(test)]
mod multiplier_tests {
    #[test]
    fn the_menu_s_multiplier_is_followed_within_what_the_swap_chain_makes() {
        use super::multiplier_for;
        // A card that makes one (NVIDIA, AMD): 2x whatever is asked.
        assert_eq!([2, 3, 4].map(|w| multiplier_for(w, 2)), [2, 2, 2]);
        // Up to 4x (Intel Arc): as asked.
        assert_eq!([2, 3, 4].map(|w| multiplier_for(w, 4)), [2, 3, 4]);
        assert_eq!(multiplier_for(4, 3), 3);
    }
}

#[cfg(test)]
mod result_tests {
    #[test]
    fn warnings_go_on_and_failures_stop() {
        assert!(super::ok(0));
        assert!(super::ok(1));
        assert!(super::ok(7));
        assert!(!super::ok(-1));
        assert!(!super::ok(i32::MIN));
    }
}

#[cfg(test)]
mod ui_tests {
    use super::{RES_UI, UI_MODE_BACKBUFFER_HUDLESS, UI_MODE_HUDLESS_UITEXTURE, ui_line, ui_mode, ui_texture_of};

    #[test]
    fn the_interface_goes_as_a_ui_texture_unless_asked_for_the_hudless_colour_alone() {
        // Not said, or anything else: the UI texture over the HUD-less colour.
        assert!([None, Some(""), Some("1"), Some("ui"), Some("on")].into_iter().all(ui_texture_of));
        assert!(![Some("hudless"), Some(" HUDLESS "), Some("0"), Some("off"), Some("false"), Some("no")].into_iter().any(ui_texture_of));
        assert_eq!((ui_mode(true), ui_mode(false)), (UI_MODE_HUDLESS_UITEXTURE, UI_MODE_BACKBUFFER_HUDLESS));
        // libxess_fg.dll 1.3.1: modes 3 and 5 want the HUD-less colour and the UI texture, 4 the HUD-less colour; the UI is its fourth resource.
        assert_eq!((UI_MODE_HUDLESS_UITEXTURE, UI_MODE_BACKBUFFER_HUDLESS, RES_UI), (3, 4, 3));
        assert!(ui_line(true).contains("UI texture") && ui_line(false).contains("alone"));
    }
}
