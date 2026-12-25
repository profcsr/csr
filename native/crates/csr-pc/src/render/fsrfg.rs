//! AMD's FSR frame generation (`frame_generator = fsr`), through AMD's library beside its upscaler ([`super::fsr`]: the loader in `fsr\` and
//! `amd_fidelityfx_framegeneration_dx12.dll` beside it), which runs the newest version the card has (FSR 4's frame generation where the card has
//! it, else FSR 3.1's). One picture is generated to each of the engine's (2x). It goes one of two ways, both changed while the game runs (the
//! window's buffers made anew for AMD's swap chain or ours: [`super::fgswitch`]):
//!
//! * AMD's swap chain (`fsr_fg_swapchain = on`, `LARP_FSR_FG_SWAPCHAIN=1`; AMD RX 6000 to 9000 cards): AMD's replacement swap chain is made in place
//!   of ours ([`swap_chain`]) and generates and paces the pictures itself at each present (on RX 9000 with a recent driver, by the driver's flip
//!   metering). Each frame is configured and prepared on the list that draws it into the window ([`tag`]), with the picture as the window shows
//!   it before the interface and our panels are laid over it, so they are kept out of the generated pictures. Our pacer, Frame Warp and the
//!   refresh hold stay off then (no double pacing). `LARP_FSR_FG_ASYNC=1` (off unless asked) lets AMD's presenter run the generation
//!   on its own compute queue (larp measured +4.8 % in a busy street); the picture without the interface then goes through two copies of ours,
//!   taken in turn, as AMD's documentation asks. Nothing of ours waits for AMD's queue: that rests on a generation ending within two of the
//!   engine's frames, which is why it is asked for, not on by default.
//! * Our pacer (the default, as larp's, and on any card where AMD's swap chain is not made): the three calls in the order FSR 4 wants
//!   (configuration, preparation, generation) on the pacer's list ([`Context::generate`]), the context kept off any swap chain
//!   (`FFX_FRAMEGENERATION_FLAG_NO_SWAPCHAIN_CONTEXT_NOTIFY`), and the pictures shown by `screen_generated.rs` like DLSS's.
//!
//! Ported from larp (`crates/larp-gpu/src/fsrfg.rs`, GPL-3.0-or-later), which took AMD's swap chain from MrEikka/jaxe (tag v2026.12.15.3,
//! `make_proxy`, `proxy_off`, `generation_callback`) and the HDR10 transfer from merller, zeref and larp-more-better; the swap chain's header
//! version rule and the waitable drain (`LARP_FG_WAITABLE_DRAIN`, VIctory Bogdy V3.0, FidelityFX-SDK issue #206) are larp's. An earlier
//! fork's `screen.rs` carries it (GPL-3.0-or-later; see NOTICE.md).
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering::*};
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::Instant;

use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::core::Interface;

use super::fsr::{self, Backend, Header, NONE, Named, READ, WRITTEN, alone, describe};
use super::generate::{Inputs, Lie, View};

/// The description kinds of `ffx_framegeneration.h` and `dx12/ffx_api_framegeneration_dx12.h`.
const CREATE: u64 = fsr::FRAME_GENERATION;
const CONFIGURE: u64 = 0x2_0002;
const GENERATE: u64 = 0x2_0003;
const PREPARE_V2: u64 = 0x2_000C;
const MEMORY: u64 = 0x2_0007;
const CREATE_VERSION: u64 = 0x2_000E;
const OVERRIDE_VERSION: u64 = 5;
const CREATE_SWAP_CHAIN: u64 = 0x3_0006;
const WAIT_FOR_PRESENTS: u64 = 0x3_0007;
const SWAP_CHAIN_VERSION: u64 = 0x3_000B;

/// `FfxApiCreateContextFramegenerationFlags`.
const MOTION_VECTORS_AT_OUTPUT: u32 = 1 << 1;
const MOTION_VECTORS_JITTERED: u32 = 1 << 2;
const DEPTH_INVERTED: u32 = 1 << 3;
const HIGH_DYNAMIC_RANGE: u32 = 1 << 5;
/// `FFX_FRAMEGENERATION_FLAG_NO_SWAPCHAIN_CONTEXT_NOTIFY`.
const NO_SWAP_CHAIN: u32 = 1 << 3;
/// `FFX_FRAMEGENERATION_VERSION`: the headers these descriptions are from (4.0.2).
const HEADERS_VERSION: u32 = (4 << 22) | 2;
/// `FfxApiResourceState`: a texture of ours at home between lists (the common layout).
const COMMON: u32 = 1 << 0;
/// `FfxApiBackbufferTransferFunction`.
const TRANSFER_SRGB: u32 = 0;
const TRANSFER_PQ: u32 = 1;
const TRANSFER_SCRGB: u32 = 2;
/// `FFX_API_RETURN_OK`, `FFX_API_RETURN_ERROR`.
const OK: u32 = 0;
const ERROR: u32 = 1;

#[repr(C)]
struct CreateDesc {
    header: Header,
    flags: u32,
    display: [u32; 2],
    max_render: [u32; 2],
    format: u32,
}

#[repr(C)]
struct CreateVersion {
    header: Header,
    version: u32,
}

#[repr(C)]
struct OverrideVersion {
    header: Header,
    id: u64,
}

/// `ffxConfigureDescFrameGeneration`.
#[repr(C)]
struct Configure {
    header: Header,
    swap_chain: *mut c_void,
    present_callback: *const c_void,
    present_callback_context: *mut c_void,
    generation_callback: *const c_void,
    generation_callback_context: *mut c_void,
    enabled: bool,
    allow_async: bool,
    hudless: Named,
    flags: u32,
    only_generated: bool,
    rect: [i32; 4],
    frame: u64,
}

/// `ffxDispatchDescFrameGenerationPrepareV2`.
#[repr(C)]
struct Prepare {
    header: Header,
    frame: u64,
    flags: u32,
    list: *mut c_void,
    render: [u32; 2],
    jitter: [f32; 2],
    vectors_scale: [f32; 2],
    frame_ms: f32,
    reset: bool,
    near: f32,
    far: f32,
    fov: f32,
    meters: f32,
    depth: Named,
    vectors: Named,
    position: [f32; 3],
    up: [f32; 3],
    right: [f32; 3],
    forward: [f32; 3],
}

/// `ffxDispatchDescFrameGeneration`.
#[repr(C)]
struct Generate {
    header: Header,
    list: *mut c_void,
    picture: Named,
    outputs: [Named; 4],
    count: u32,
    reset: bool,
    transfer: u32,
    luminance: [f32; 2],
    rect: [i32; 4],
    frame: u64,
}

#[repr(C)]
#[derive(Default)]
struct MemoryUsage {
    total: u64,
    aliasable: u64,
}

#[repr(C)]
struct MemoryQuery {
    header: Header,
    usage: *mut MemoryUsage,
}

/// `ffxCreateContextDescFrameGenerationSwapChainForHwndDX12`.
#[repr(C)]
struct CreateSwapChain {
    header: Header,
    swap_chain: *mut *mut c_void,
    hwnd: *mut c_void,
    desc: *const DXGI_SWAP_CHAIN_DESC1,
    fullscreen: *const DXGI_SWAP_CHAIN_FULLSCREEN_DESC,
    factory: *mut c_void,
    queue: *mut c_void,
}

// The headers' layouts on x64.
const _: () = {
    assert!(size_of::<Named>() == 48);
    assert!(size_of::<CreateDesc>() == 40);
    assert!(size_of::<Configure>() == 144);
    assert!(size_of::<Prepare>() == 232);
    assert!(size_of::<Generate>() == 312);
    assert!(size_of::<CreateSwapChain>() == 64);
};

fn held<T>(lock: &'static Mutex<T>) -> MutexGuard<'static, T> {
    lock.lock().unwrap_or_else(|e| e.into_inner())
}

fn yes(value: Option<&str>) -> Option<bool> {
    match value?.trim().to_ascii_lowercase().as_str() {
        "1" | "on" | "true" | "yes" | "amd" => Some(true),
        "0" | "off" | "false" | "no" | "ours" | "pacer" => Some(false),
        _ => None,
    }
}

// ---- What is wanted -----------------------------------------------------------------------------------------------------------------------

/// The settings' `fsr_fg_swapchain`: 0 not said, 1 on, 2 off.
static ROW: AtomicU8 = AtomicU8::new(0);

pub(crate) fn ask_swap_chain(on: Option<bool>) {
    ROW.store(on.map_or(0, |on| if on { 1 } else { 2 }), Relaxed);
}

/// Whether AMD's swap chain is the way: `LARP_FSR_FG_SWAPCHAIN` wins over the row; neither said, our pacer (larp's default). The row is
/// followed while the game runs.
fn swap_chain_of(env: Option<bool>, row: u8) -> bool {
    env.unwrap_or(row == 1)
}

/// Whether the generation may run on AMD's compute queue (`LARP_FSR_FG_ASYNC`); not said, not.
fn async_of(env: Option<bool>) -> bool {
    env.unwrap_or(false)
}

/// AMD's swap chain is the way FSR's pictures go now, where it can be made (the switch read once, the row as it is now).
fn swap_chain_wanted() -> bool {
    static ENV: OnceLock<Option<bool>> = OnceLock::new();
    swap_chain_of(*ENV.get_or_init(|| yes(std::env::var("LARP_FSR_FG_SWAPCHAIN").ok().as_deref())), ROW.load(Relaxed))
}

fn async_on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let on = async_of(yes(std::env::var("LARP_FSR_FG_ASYNC").ok().as_deref()));
        if on {
            tracing::info!("FSR frame generation: AMD's swap chain may generate on its own compute queue (LARP_FSR_FG_ASYNC); the picture without the interface goes through two copies of ours, taken in turn");
        }
        on
    })
}

/// Whether AMD's frame generation is to be had: the library is ready with it beside the upscaler.
pub(super) fn there() -> bool {
    OFFERED.get().is_some_and(|o| !o.is_empty())
}

/// The versions of AMD's frame generation for this card, said when the library is ready ([`super::fsr::install`]).
static OFFERED: OnceLock<Vec<(u64, String)>> = OnceLock::new();

pub(super) fn found(device: &ID3D12Device) {
    let Some(library) = fsr::library() else { return };
    let offered = if library.configure.is_some() { fsr::offered(library, device, CREATE) } else { Vec::new() };
    match offered.is_empty() {
        true => tracing::info!("FSR frame generation: not to be had (no amd_fidelityfx_framegeneration_dx12.dll beside the loader, or none for this card)"),
        false => tracing::info!("FSR frame generation: versions {}", offered.iter().map(|(_, n)| n.as_str()).collect::<Vec<_>>().join(", ")),
    }
    let _ = OFFERED.set(offered);
}

/// The version `LARP_FSR_FG_VERSION` asks for (`3.1`, `4.0`: the first offered whose name holds it), if it names one this card has.
fn pinned() -> Option<(u64, String)> {
    static PINNED: OnceLock<Option<(u64, String)>> = OnceLock::new();
    PINNED
        .get_or_init(|| {
            let asked = std::env::var("LARP_FSR_FG_VERSION").ok()?.trim().to_owned();
            let found = pick_pinned(OFFERED.get()?, &asked).cloned();
            match &found {
                Some((_, name)) => tracing::info!("FSR frame generation: version {name}, as LARP_FSR_FG_VERSION asks"),
                None if !asked.is_empty() && !asked.eq_ignore_ascii_case("default") => tracing::warn!("FSR frame generation: LARP_FSR_FG_VERSION={asked} names no version this card has; the newest is taken"),
                None => {}
            }
            found
        })
        .clone()
}

fn pick_pinned<'a>(offered: &'a [(u64, String)], asked: &str) -> Option<&'a (u64, String)> {
    if asked.is_empty() || asked.eq_ignore_ascii_case("default") {
        return None;
    }
    offered.iter().find(|(_, name)| name.contains(asked))
}

/// The creation marks for these inputs and pictures; a context is made again when they change.
pub(super) fn flags(inverted: bool, jittered: bool, at_output: bool, hdr: bool) -> u32 {
    [(inverted, DEPTH_INVERTED), (jittered, MOTION_VECTORS_JITTERED), (at_output, MOTION_VECTORS_AT_OUTPUT), (hdr, HIGH_DYNAMIC_RANGE)]
        .into_iter()
        .filter(|&(on, _)| on)
        .fold(0, |all, (_, flag)| all | flag)
}

/// Whether a picture of `format` is of a high dynamic range: half floats are linear scRGB; ten bits are HDR10 (PQ) while the window shows HDR.
fn hdr_with(format: DXGI_FORMAT, hdr10: bool) -> bool {
    format == DXGI_FORMAT_R16G16B16A16_FLOAT || (format == DXGI_FORMAT_R10G10B10A2_UNORM && hdr10)
}

/// The transfer function and the luminance the library is told of for the picture: scRGB's 1.0 is 80 nits; HDR10 goes to 10000 nits.
fn transfer_and_luminance(format: DXGI_FORMAT, hdr10: bool) -> (u32, [f32; 2]) {
    if format == DXGI_FORMAT_R16G16B16A16_FLOAT {
        (TRANSFER_SCRGB, [0.0, 80.0])
    } else if format == DXGI_FORMAT_R10G10B10A2_UNORM && hdr10 {
        (TRANSFER_PQ, [0.0, 10000.0])
    } else {
        (TRANSFER_SRGB, [0.0, 0.0])
    }
}

/// What a frame gives the preparation: the engine's own description of it, its camera, and how long it took.
struct Said<'a> {
    inputs: &'a Inputs,
    view: Option<&'a View>,
    frame_ms: f32,
    reset: bool,
}

impl Said<'_> {
    fn prepare(&self, frame: u64, flags: u32, list: &ID3D12GraphicsCommandList7, state: u32) -> Prepare {
        let s = &self.inputs.said;
        let [right, up, forward, position] = self.view.map_or([[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0], [0.0; 3]], View::axes);
        Prepare {
            header: alone(PREPARE_V2),
            frame,
            flags,
            list: list.as_raw(),
            render: s.render,
            jitter: s.jitter,
            vectors_scale: s.vectors_scale.map(|v| if v == 0.0 { 1.0 } else { v }),
            frame_ms: self.frame_ms,
            reset: self.reset,
            near: s.planes[0],
            far: s.planes[1],
            fov: s.fov,
            // (As AMD's sample: the library's own unit.)
            meters: 0.0,
            depth: describe(&self.inputs.copies.depth, state),
            vectors: describe(&self.inputs.copies.vectors, state),
            position,
            up,
            right,
            forward,
        }
    }
}

// ---- A context --------------------------------------------------------------------------------------------------------------------------

/// A frame generation context of the library's.
pub(super) struct Context {
    handle: *mut c_void,
    /// The library that made it: AMD's, or DittoSR's ([`super::fsr::ditto`], `frame_generator = ditto`).
    library: &'static fsr::Library,
    pub(super) ditto: bool,
    /// The number of the next frame given to it.
    next: AtomicU64,
    /// What it was made for: the size it generates at, the format, the largest render size, the creation marks.
    pub(super) of: ([u32; 2], DXGI_FORMAT, [u32; 2], u32),
    pub(super) provider: String,
    last: Mutex<Option<Instant>>,
}

// SAFETY: the library's name for something, used under the screen's lock (or the proxy's), one thread at a time.
unsafe impl Send for Context {}
// SAFETY: as above.
unsafe impl Sync for Context {}

impl Drop for Context {
    /// (Only when no list that names it is still to run, and, on AMD's swap chain, after it is detached: [`Proxy::off`].)
    fn drop(&mut self) {
        // SAFETY: made by the library for us; nobody uses it any more.
        let said = unsafe { (self.library.destroy)(&mut self.handle, std::ptr::null()) };
        if said != OK {
            tracing::warn!("FSR frame generation: the context could not be destroyed ({said})");
        }
    }
}

impl Context {
    /// A context for pictures of `size` and `format`, from frames of `render` at the most, with creation marks `flags` ([`flags`]); `ditto`: by
    /// DittoSR's library (FidelityFX's frame generation in its `amd_fidelityfx_dx12.dll`, which generates where its `dittosr.ini` has
    /// `frame_gen=1`), on our pacer only and of no version asked for, as larp's DittoSR generator (larp 155x `dlssfg.rs` `Generator::Ditto`).
    pub(super) fn make(device: &ID3D12Device, size: [u32; 2], format: DXGI_FORMAT, render: [u32; 2], flags: u32, ditto: bool) -> Result<Context, String> {
        let fsr = if ditto { fsr::ditto().ok_or("DittoSR's library is not there")? } else { fsr::library().ok_or("AMD's library is not there")? };
        let create = |pin: Option<u64>| {
            let mut backend = Backend { header: alone(fsr::BACKEND), device: device.as_raw() };
            let mut over = OverrideVersion { header: Header { kind: OVERRIDE_VERSION, next: &mut backend.header }, id: pin.unwrap_or(0) };
            let after: *mut Header = if pin.is_some() { &mut over.header } else { &mut backend.header };
            let mut version = CreateVersion { header: Header { kind: CREATE_VERSION, next: after }, version: HEADERS_VERSION };
            let mut desc = CreateDesc { header: Header { kind: CREATE, next: &mut version.header }, flags, display: size, max_render: render, format: fsr::number(format) };
            let mut handle = std::ptr::null_mut();
            // SAFETY: a chain of descriptions that live until the call returns.
            let said = unsafe { (fsr.create)(&mut handle, &mut desc.header, std::ptr::null()) };
            (said, handle)
        };
        let pin = if ditto { None } else { pinned() };
        let (mut said, mut handle) = create(pin.as_ref().map(|(id, _)| *id));
        if pin.is_some() && (said != OK || handle.is_null()) {
            tracing::warn!("FSR frame generation: the version LARP_FSR_FG_VERSION asks for is refused ({said}); the newest instead");
            (said, handle) = create(None);
        }
        if said != OK || handle.is_null() {
            return Err(format!("the context for {size:?} of format {} from {render:?} is refused ({said})", format.0));
        }
        let provider = fsr::provider(fsr, &mut handle).unwrap_or_else(|| "?".into());
        let mut usage = MemoryUsage::default();
        let mut query = MemoryQuery { header: alone(MEMORY), usage: &mut usage };
        // SAFETY: a context the library made, and a place for the answer.
        let memory = if unsafe { (fsr.query)(&mut handle, &mut query.header) } == OK { usage.total } else { 0 };
        let by = if ditto { "DittoSR's" } else { "AMD's" };
        tracing::info!("FSR frame generation: {provider} ({by}) made for {size:?} of format {} from {render:?}, marks {flags:#x}, {} MB", format.0, memory >> 20);
        Ok(Context { handle, library: fsr, ditto, next: AtomicU64::new(0), of: (size, format, render, flags), provider, last: Mutex::new(None) })
    }

    /// How long since the last frame given to it, in milliseconds (none before: a frame's time at 60 a second).
    fn frame_ms(&self) -> f32 {
        let now = Instant::now();
        let last = self.last.lock().unwrap_or_else(|e| e.into_inner()).replace(now);
        last.map_or(1000.0 / 60.0, |l| (now - l).as_secs_f32() * 1000.0).clamp(1.0, 250.0)
    }

    /// Our pacer's way: records on `list` the picture between the frame before and `picture` (the engine's, without the interface) into `into`.
    /// The textures it reads are at [`Lie::Read`], `into` at [`Lie::Written`]; they are left so.
    ///
    /// # Safety
    /// `list` is open; all named lives, as does the context, until it has run.
    #[allow(clippy::too_many_arguments)]
    pub(super) unsafe fn generate(
        &self,
        list: &ID3D12GraphicsCommandList7,
        picture: &ID3D12Resource,
        into: &ID3D12Resource,
        inputs: &Inputs,
        view: &View,
        reset: bool,
        hdr10: bool,
    ) -> Result<(), String> {
        let fsr = self.library;
        let configure = fsr.configure.ok_or("the library does not configure")?;
        let frame = self.next.fetch_add(1, Relaxed);
        let (size, format, ..) = self.of;
        let rect = [0, 0, size[0] as i32, size[1] as i32];
        let mut handle = self.handle;
        let setup = Configure {
            header: alone(CONFIGURE),
            swap_chain: std::ptr::null_mut(),
            present_callback: std::ptr::null(),
            present_callback_context: std::ptr::null_mut(),
            generation_callback: std::ptr::null(),
            generation_callback_context: std::ptr::null_mut(),
            enabled: true,
            allow_async: false,
            hudless: NONE,
            flags: NO_SWAP_CHAIN,
            only_generated: false,
            rect,
            frame,
        };
        // SAFETY: a context of the library's, a description that lives for the call.
        let said = unsafe { configure(&mut handle, &setup.header) };
        if said != OK {
            return Err(format!("the configuration is refused ({said})"));
        }
        let prepare = Said { inputs, view: Some(view), frame_ms: self.frame_ms(), reset }.prepare(frame, NO_SWAP_CHAIN, list, READ);
        // SAFETY: as above; an open list of ours and live textures.
        let said = unsafe { (fsr.dispatch)(&mut handle, &prepare.header) };
        if said != OK {
            return Err(format!("the preparation is refused ({said})"));
        }
        let mut outputs = [NONE; 4];
        outputs[0] = describe(into, WRITTEN);
        let (transfer, luminance) = transfer_and_luminance(format, hdr10);
        let generate = Generate { header: alone(GENERATE), list: list.as_raw(), picture: describe(picture, READ), outputs, count: 1, reset, transfer, luminance, rect, frame };
        // SAFETY: as above.
        match unsafe { (fsr.dispatch)(&mut handle, &generate.header) } {
            OK => Ok(()),
            said => Err(format!("the generation is refused ({said})")),
        }
    }
}

// ---- AMD's swap chain ---------------------------------------------------------------------------------------------------------------------

/// `FFX_FRAMEGENERATION_SWAPCHAIN_DX12_MAKE_VERSION`.
const fn swap_chain_version(major: u32, minor: u32, patch: u32) -> u32 {
    (major << 22) | (minor << 12) | patch
}

/// The swap chain headers these descriptions are from: 3.1.6 (FidelityFX SDK 2.0.0 and 2.1.0) and 4.0.0 (2.2.0 on), alike in this layout.
const SWAP_CHAIN_HEADERS: [u32; 2] = [swap_chain_version(3, 1, 6), swap_chain_version(4, 0, 0)];

/// The header version the swap chain of the version named `name` is told: the newest of ours not newer than its own (the 3.1.6 one of
/// `amd_fidelityfx_framegeneration_dx12.dll` 4.0.0.604 refuses 4.0.0 with FFX 6); a name that says nothing, at least 3.1.5. (Larp's.)
fn swap_chain_header_version(name: &str) -> u32 {
    let mut parts = name.trim().split(|c: char| !c.is_ascii_digit()).filter(|p| !p.is_empty()).map(|p| p.parse::<u32>().ok());
    let (Some(Some(major)), Some(Some(minor)), patch) = (parts.next(), parts.next(), parts.next()) else {
        return swap_chain_version(3, 1, 5);
    };
    let own = swap_chain_version(major.min(0x3ff), minor.min(0x3ff), patch.flatten().unwrap_or(0).min(0xfff));
    SWAP_CHAIN_HEADERS.iter().copied().filter(|&v| v <= own).max().unwrap_or(own.max(swap_chain_version(3, 1, 5)))
}

/// The swap chain to ask for among those offered: the first whose name begins with `asked` (`LARP_FSR_FG_SWAPCHAIN_VERSION`), else the newest.
fn pick_swap_chain<'a>(offered: &'a [(u64, String)], asked: Option<&str>) -> Option<&'a (u64, String)> {
    asked.and_then(|want| offered.iter().find(|(_, n)| n.starts_with(want))).or_else(|| {
        offered.iter().max_by_key(|(_, n)| {
            let v: Vec<u32> = n.split(|c: char| !c.is_ascii_digit()).filter_map(|p| p.parse().ok()).collect();
            (v.first().copied().unwrap_or(0), v.get(1).copied().unwrap_or(0), v.get(2).copied().unwrap_or(0))
        })
    })
}

/// The colour without the interface goes to AMD's swap chain only at its buffers' size and format (FidelityFX's rule).
fn hudless_fits(hudless: [u32; 2], hudless_format: DXGI_FORMAT, buffers: [u32; 2], buffers_format: DXGI_FORMAT) -> bool {
    hudless == buffers && hudless_format == buffers_format
}

/// AMD's swap chain context, the frame generation context configured on it, and what each frame was.
struct Proxy {
    handle: *mut c_void,
    /// Our reference to AMD's swap chain (the window's buffers hold their own); let go of before the context goes.
    chain: Option<IDXGISwapChain3>,
    size: [u32; 2],
    format: DXGI_FORMAT,
    device: ID3D12Device,
    fg: Option<Context>,
    /// The frame generation is configured on the swap chain, with this frame's number last; and whether it generates.
    configured: Option<(u64, bool)>,
    frame: u64,
    /// With [`async_on`]: two copies of the picture without the interface, taken in turn, and what they were made for.
    copies: Option<((u64, u32, i32), [ID3D12Resource; 2])>,
    /// The swap chain's waitable object, with `LARP_FG_WAITABLE_DRAIN=1`.
    waitable: usize,
}

// SAFETY: used under [`PROXY`]'s lock; AMD's library sees to its own threads.
unsafe impl Send for Proxy {}

static PROXY: Mutex<Option<Proxy>> = Mutex::new(None);
/// AMD's swap chain presents now (made at the swap chain's creation, until [`forget`]).
static PRESENTS: AtomicBool = AtomicBool::new(false);
/// Why AMD's swap chain was last asked for and not made (cleared when one is made).
static NOT_USED: Mutex<Option<String>> = Mutex::new(None);

fn not_used() -> Option<String> {
    held(&NOT_USED).clone()
}

/// Counts since the start: frames configured to generate, pictures AMD's presenter generated, and generations that failed.
static DUE: AtomicU64 = AtomicU64::new(0);
static MADE: AtomicU64 = AtomicU64::new(0);
static FAILED: AtomicU64 = AtomicU64::new(0);

pub(crate) fn presents() -> bool {
    PRESENTS.load(Acquire)
}

/// What is said of FSR's frame generation for the menu, while it makes pictures: on AMD's swap chain, or why not there.
pub(crate) fn status() -> Option<String> {
    if !presents() {
        return not_used().map(|why| format!("FSR 2x running by our pacer (AMD's swap chain is not made: {why})"));
    }
    let provider = held(&PROXY).as_ref().and_then(|p| p.fg.as_ref().map(|c| c.provider.clone()));
    Some(format!("FSR {} 2x running on AMD's swap chain{}", provider.unwrap_or_default(), if async_on() { ", on its compute queue" } else { "" }))
}

/// What the menu's FSR rows say: whether AMD's swap chain presents now, or why not.
pub(crate) fn row_status() -> String {
    use csr_core::i18n::{format, text};
    match (presents(), not_used(), can_make()) {
        (true, ..) if async_on() => text("fg.amd.presents_async").into(),
        (true, ..) => text("fg.amd.presents").into(),
        (false, Some(why), _) => format("fg.amd.not_made", &[&why]),
        (false, None, Ok(())) => text("fg.amd.made_when_on").into(),
        (false, None, Err(why)) => format("fg.amd.our_pacer", &[&why]),
    }
}

/// What the renderer's line says of AMD's swap chain since the last one; none if it does not present.
pub(crate) fn line() -> Option<String> {
    static BEFORE: Mutex<[u64; 3]> = Mutex::new([0; 3]);
    if !presents() {
        return None;
    }
    let now = [DUE.load(Relaxed), MADE.load(Relaxed), FAILED.load(Relaxed)];
    let before = std::mem::replace(&mut *held(&BEFORE), now);
    let [due, made, failed] = [0, 1, 2].map(|i| now[i] - before[i]);
    Some(format!("FSR frame generation on AMD's swap chain: {due} frames to generate, {made} generated by AMD's presenter, {failed} failed"))
}

/// AMD's swap chain can be made for FSR's frame generation now: asked for, FSR's frame generation there, an AMD RX 6000 to 9000 card.
pub(super) fn can_make() -> Result<(), &'static str> {
    can_make_on(super::card::amd() && super::card::arch() != super::card::Arch::Other)
}

fn can_make_on(device_is_amd_rdna: bool) -> Result<(), &'static str> {
    if !swap_chain_wanted() {
        Err("our pacer shows them (fsr_fg_swapchain is off)")
    } else if !device_is_amd_rdna {
        Err("AMD's swap chain is made on AMD RX 6000 to 9000 cards only")
    } else if !there() {
        Err("AMD's frame generation is not beside its upscaler (amd_fidelityfx_framegeneration_dx12.dll in fsr\\)")
    } else {
        Ok(())
    }
}

/// AMD's swap chain for the window in place of ours, for FSR's frame generation asked for now; none: ours (said why).
pub(super) fn swap_chain(device: &ID3D12Device, factory: &IDXGIFactory2, queue: &ID3D12CommandQueue, hwnd: HWND, desc: &DXGI_SWAP_CHAIN_DESC1) -> Option<IDXGISwapChain3> {
    let made = (|| -> Result<Proxy, String> {
        let fsr = fsr::library().ok_or("AMD's library is not there")?;
        let offered = fsr::offered(fsr, device, CREATE_SWAP_CHAIN);
        let asked = std::env::var("LARP_FSR_FG_SWAPCHAIN_VERSION").ok().map(|v| v.trim().to_owned()).filter(|v| !v.is_empty());
        let (id, name) = pick_swap_chain(&offered, asked.as_deref()).ok_or_else(|| format!("AMD's library offers no swap chain ({offered:?})"))?;
        let told = swap_chain_header_version(name);
        let mut version = CreateVersion { header: alone(SWAP_CHAIN_VERSION), version: told };
        let mut pin = OverrideVersion { header: Header { kind: OVERRIDE_VERSION, next: &mut version.header }, id: *id };
        let factory: IDXGIFactory = factory.cast().map_err(|e| e.to_string())?;
        let mut raw = std::ptr::null_mut();
        let mut create = CreateSwapChain {
            header: Header { kind: CREATE_SWAP_CHAIN, next: &mut pin.header },
            swap_chain: &mut raw,
            hwnd: hwnd.0,
            desc,
            fullscreen: std::ptr::null(),
            factory: factory.as_raw(),
            queue: queue.as_raw(),
        };
        let mut handle = std::ptr::null_mut();
        // SAFETY: a live factory, window and queue, and descriptions that live for the call.
        let said = unsafe { (fsr.create)(&mut handle, &mut create.header, std::ptr::null()) };
        if said != OK || handle.is_null() || raw.is_null() {
            if !handle.is_null() {
                // SAFETY: the context the call made.
                unsafe { (fsr.destroy)(&mut handle, std::ptr::null()) };
            }
            return Err(format!("AMD's swap chain {name} is refused ({said})"));
        }
        // SAFETY: the call hands out one reference of its own.
        let four = unsafe { IDXGISwapChain4::from_raw(raw) };
        let chain = match four.cast::<IDXGISwapChain3>() {
            Ok(chain) => chain,
            Err(e) => {
                drop(four);
                // SAFETY: the context the call made; its swap chain was let go of.
                unsafe { (fsr.destroy)(&mut handle, std::ptr::null()) };
                return Err(e.to_string());
            }
        };
        tracing::info!(
            "FSR frame generation: AMD's swap chain {name} is the window's (headers {}.{}.{}; of {:?}); it generates and paces the pictures",
            told >> 22,
            (told >> 12) & 0x3ff,
            told & 0xfff,
            offered.iter().map(|(_, n)| n.as_str()).collect::<Vec<_>>()
        );
        tracing::info!("FSR frame generation: {}", super::generate::UI_ON_AMD_SWAP_CHAIN);
        let waitable = waitable(&four);
        Ok(Proxy { handle, chain: Some(chain), size: [desc.Width, desc.Height], format: desc.Format, device: device.clone(), fg: None, configured: None, frame: 0, copies: None, waitable })
    })();
    match made {
        Ok(proxy) => {
            let chain = proxy.chain.clone();
            drop(held(&PROXY).replace(proxy));
            held(&NOT_USED).take();
            PRESENTS.store(true, Release);
            chain
        }
        Err(why) => {
            tracing::warn!("FSR frame generation: AMD's swap chain is not made: {why}; our pacer shows FSR's pictures (until another choice in the menu)");
            *held(&NOT_USED) = Some(why);
            None
        }
    }
}

/// With `LARP_FG_WAITABLE_DRAIN=1`: the swap chain's waitable object, whose signals [`after_present`] takes without waiting (a semaphore nobody
/// takes fills, and AMD's thread that signals it then spins: FidelityFX-SDK #206). 0: none, or not asked for.
fn waitable(chain: &IDXGISwapChain4) -> usize {
    if !super::screen::on("LARP_FG_WAITABLE_DRAIN") {
        return 0;
    }
    // SAFETY: a plain call on the live swap chain.
    let handle = unsafe { chain.GetFrameLatencyWaitableObject() };
    if handle.is_invalid() || handle.0.is_null() {
        tracing::info!("FSR frame generation: AMD's swap chain has no waitable object to take (LARP_FG_WAITABLE_DRAIN does nothing)");
        return 0;
    }
    tracing::info!("FSR frame generation: the signals of AMD's swap chain's waitable object are taken after each present, without waiting (LARP_FG_WAITABLE_DRAIN)");
    handle.0 as usize
}

impl Proxy {
    fn chain_raw(&self) -> *mut c_void {
        self.chain.as_ref().map_or(std::ptr::null_mut(), |c| c.as_raw())
    }

    /// The frame generation goes off the swap chain: its presents are waited for, and it is configured off. Nothing if it is not on.
    fn off(&mut self) {
        let (Some((frame, _)), Some(fsr)) = (self.configured.take(), fsr::library()) else { return };
        // SAFETY: the live swap chain context; this waits for its presents.
        let said = unsafe { (fsr.dispatch)(&mut self.handle, &alone(WAIT_FOR_PRESENTS)) };
        if said != OK {
            tracing::warn!("FSR frame generation: waiting for AMD's presents failed ({said})");
        }
        if let (Some(fg), Some(configure)) = (&self.fg, fsr.configure) {
            let mut handle = fg.handle;
            let off = self.configuration(false, NONE, frame);
            // SAFETY: the frame generation context is still there.
            let said = unsafe { configure(&mut handle, &off.header) };
            if said != OK {
                tracing::warn!("FSR frame generation: AMD's swap chain does not let go of the frame generation ({said})");
            }
        }
    }

    fn configuration(&self, enabled: bool, hudless: Named, frame: u64) -> Configure {
        let generation = enabled.then(|| self.fg.as_ref().map(|fg| fg.handle)).flatten();
        Configure {
            header: alone(CONFIGURE),
            swap_chain: self.chain_raw(),
            present_callback: std::ptr::null(),
            present_callback_context: std::ptr::null_mut(),
            generation_callback: if generation.is_some() { generated as *const c_void } else { std::ptr::null() },
            generation_callback_context: generation.unwrap_or(std::ptr::null_mut()),
            enabled,
            allow_async: enabled && async_on(),
            hudless,
            flags: 0,
            only_generated: false,
            rect: [0, 0, self.size[0] as i32, self.size[1] as i32],
            frame,
        }
    }

    /// The picture without the interface as AMD's presenter is to read it: with [`async_on`], copied into one of our two first. `list` is open.
    fn hudless(&mut self, list: &ID3D12GraphicsCommandList7, hudless: &ID3D12Resource, frame: u64) -> Result<Named, String> {
        if !async_on() {
            return Ok(describe(hudless, COMMON));
        }
        // SAFETY: a plain question.
        let desc = unsafe { hudless.GetDesc() };
        let of = (desc.Width, desc.Height, desc.Format.0);
        if self.copies.as_ref().is_none_or(|(at, _)| *at != of) {
            // (AMD's presents of the old copies first.)
            self.off();
            let make = || super::generate::texture(&self.device, &super::generate::plain([desc.Width as u32, desc.Height], desc.Format, D3D12_RESOURCE_FLAG_NONE));
            self.copies = Some((of, [make()?, make()?]));
        }
        let copy = &self.copies.as_ref().ok_or("no copies")?.1[(frame % 2) as usize];
        // SAFETY: an open list of ours; both are at home, and live until AMD's presents are waited for.
        unsafe {
            super::generate::turn(list, &[copy], Lie::Home, Lie::CopiedInto);
            list.CopyResource(copy, hudless);
            super::generate::turn(list, &[copy], Lie::CopiedInto, Lie::Home);
        }
        Ok(describe(copy, COMMON))
    }
}

impl Drop for Proxy {
    fn drop(&mut self) {
        self.off();
        // (The frame generation context first, then our reference to the swap chain, then its context.)
        self.fg = None;
        drop(self.chain.take());
        if self.waitable != 0 {
            // SAFETY: the handle taken from the swap chain, ours to close.
            unsafe { windows_sys::Win32::Foundation::CloseHandle(self.waitable as *mut c_void) };
        }
        if let Some(fsr) = fsr::library().filter(|_| !self.handle.is_null()) {
            // SAFETY: our swap chain context, whose presents were waited for.
            let said = unsafe { (fsr.destroy)(&mut self.handle, std::ptr::null()) };
            if said != OK {
                tracing::warn!("FSR frame generation: AMD's swap chain context could not be destroyed ({said})");
            }
        }
    }
}

/// AMD's presenter calls this with its own list and pictures: the generation itself. It shows what it made before the engine's own picture.
unsafe extern "C" fn generated(params: *mut Header, effect: *mut c_void) -> u32 {
    let Some(fsr) = fsr::library() else { return ERROR };
    let mut effect = effect;
    // SAFETY: the library's description; the context lives while it is configured ([`Proxy::off`] before it goes).
    let said = unsafe { (fsr.dispatch)(&mut effect, params) };
    if said == OK {
        MADE.fetch_add(1, Relaxed);
        super::fgskip::shown(0, 1);
        static SAID: std::sync::Once = std::sync::Once::new();
        SAID.call_once(|| tracing::info!("FSR frame generation: AMD's swap chain generated its first picture"));
    } else {
        FAILED.fetch_add(1, Relaxed);
        super::fgskip::dropped(1);
    }
    said
}

/// Configures and prepares the frame about to be presented on AMD's swap chain, on `list` (the one that draws it into the window): its inputs,
/// and `hudless` (the window's picture before the interface and our panels are laid over it, of the window's size and format, at home). Without
/// inputs, without the picture, or while no FSR generation is wanted, the frame is presented without one. What it returns is kept with the list,
/// with whether a picture is to be generated of the frame.
#[must_use]
pub(super) fn tag(list: &ID3D12GraphicsCommandList7, hudless: Option<&ID3D12Resource>, inputs: Option<Inputs>, bright: bool) -> Option<(Box<dyn std::any::Any + Send>, bool)> {
    let mut proxy = held(&PROXY);
    let p = proxy.as_mut()?;
    let fsr = fsr::library()?;
    let configure = fsr.configure?;
    let wanted = super::generate::fsr_wanted();
    let fits = hudless.is_some_and(|h| {
        // SAFETY: a plain question.
        let d = unsafe { h.GetDesc() };
        hudless_fits([d.Width as u32, d.Height], d.Format, p.size, p.format)
    });
    let (Some(inputs), Some(hudless), true, true) = (inputs, hudless, wanted, fits) else {
        // (Presented as it is: AMD's presenter is told so for this frame, under a number of its own.)
        if let Some((_, true)) = p.configured {
            p.frame += 1;
            let frame = p.frame;
            if let Some(fg) = &p.fg {
                let mut handle = fg.handle;
                let pause = p.configuration(false, NONE, frame);
                // SAFETY: the frame generation context is there; a description that lives for the call.
                unsafe { configure(&mut handle, &pause.header) };
            }
            p.configured = Some((frame, false));
        }
        return None;
    };
    let s = &inputs.said;
    let hdr10 = bright && p.format == DXGI_FORMAT_R10G10B10A2_UNORM;
    let marks = flags(s.inverted, s.vectors_jittered, s.vectors_size != s.render, hdr_with(p.format, hdr10));
    let of = (p.size, p.format, s.render, marks);
    // (A context made anew, or generation on again after frames without it: no history to make a picture between.)
    let mut fresh = !matches!(p.configured, Some((_, true)));
    if p.fg.as_ref().is_none_or(|fg| fg.of != of) {
        fresh = true;
        p.off();
        p.fg = None;
        match Context::make(&p.device, p.size, p.format, s.render, marks, false) {
            Ok(fg) => p.fg = Some(fg),
            Err(why) => {
                super::generate::give_up(format!("FSR: {why}"));
                return None;
            }
        }
    }
    p.frame += 1;
    let frame = p.frame;
    let colour = match p.hudless(list, hudless, frame) {
        Ok(colour) => colour,
        Err(why) => {
            super::generate::give_up(format!("FSR: {why}"));
            return None;
        }
    };
    let fg = p.fg.as_ref()?;
    let mut handle = fg.handle;
    let setup = p.configuration(true, colour, frame);
    // SAFETY: the frame generation context and a description that lives for the call; the picture lives until AMD's presents are waited for.
    let said = unsafe { configure(&mut handle, &setup.header) };
    if said != OK {
        tracing::warn!("FSR frame generation: AMD's swap chain refuses the frame ({said}); presented as it is");
        p.configured = Some((frame, false));
        return None;
    }
    p.configured = Some((frame, true));
    let prepare = Said { inputs: &inputs, view: inputs.view.as_ref(), frame_ms: fg.frame_ms(), reset: s.reset || fresh }.prepare(frame, 0, list, READ);
    let reads = [&inputs.copies.depth, &inputs.copies.vectors];
    // SAFETY: an open list of ours; the copies are at home and kept with it.
    let said = unsafe {
        super::generate::turn(list, &reads, Lie::Home, Lie::Read);
        let said = (fsr.dispatch)(&mut handle, &prepare.header);
        super::generate::turn(list, &reads, Lie::Read, Lie::Home);
        said
    };
    if said != OK {
        tracing::warn!("FSR frame generation: the preparation is refused ({said}); presented as it is");
        let pause = p.configuration(false, NONE, frame);
        // SAFETY: as above.
        unsafe { configure(&mut handle, &pause.header) };
        p.configured = Some((frame, false));
        return Some((Box::new(inputs.copies), false));
    }
    DUE.fetch_add(1, Relaxed);
    Some((Box::new(inputs.copies), true))
}

/// The window's buffers change their size: AMD's presents are waited for and the frame generation goes off until the next frame makes it anew.
pub(super) fn before_resize(size: [u32; 2], format: DXGI_FORMAT) {
    if let Some(p) = held(&PROXY).as_mut() {
        p.off();
        p.fg = None;
        p.copies = None;
        (p.size, p.format) = (size, format);
    }
}

/// Right after a present on AMD's swap chain: the engine's own picture is shown (or not), and the waitable object's signals are taken.
pub(super) fn after_present(shown: bool) {
    if shown {
        super::fgskip::shown(1, 0);
    } else {
        super::fgskip::no_receipt();
    }
    let waitable = held(&PROXY).as_ref().map_or(0, |p| p.waitable);
    if waitable != 0 {
        // SAFETY: a waitable handle of ours; a wait of nothing never blocks. (A few frames' worth at the most.)
        for _ in 0..8 {
            if unsafe { windows_sys::Win32::System::Threading::WaitForSingleObject(waitable as *mut c_void, 0) } != windows_sys::Win32::Foundation::WAIT_OBJECT_0 {
                break;
            }
        }
    }
}

/// The window's buffers go: AMD's contexts with them (after every reference of ours to its swap chain).
pub(super) fn forget() {
    PRESENTS.store(false, Release);
    drop(held(&PROXY).take());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_swap_chain_row_and_its_switches() {
        // Our pacer unless AMD's swap chain is asked for, as in larp; the switch wins over the row.
        assert!(!swap_chain_of(None, 0));
        assert!(swap_chain_of(None, 1));
        assert!(!swap_chain_of(None, 2));
        assert!(swap_chain_of(Some(true), 2));
        assert!(!swap_chain_of(Some(false), 1));
        // The compute queue only when asked for.
        assert!(!async_of(None));
        assert!(!async_of(Some(false)));
        assert!(async_of(Some(true)));
        assert_eq!(yes(Some(" On ")), Some(true));
        assert_eq!(yes(Some("pacer")), Some(false));
        assert_eq!(yes(Some("maybe")), None);
        assert_eq!(yes(None), None);
    }

    #[test]
    fn a_swap_chain_is_never_told_headers_newer_than_its_own() {
        assert_eq!(swap_chain_version(3, 1, 6), 0xC0_1006);
        assert_eq!(swap_chain_version(4, 0, 0), 4 << 22);
        assert_eq!(swap_chain_header_version("3.1.6"), 0xC0_1006);
        assert_eq!(swap_chain_header_version("3.1.5"), 0xC0_1005);
        assert_eq!(swap_chain_header_version("3.1.7"), 0xC0_1006);
        assert_eq!(swap_chain_header_version("4.0.0"), 4 << 22);
        assert_eq!(swap_chain_header_version("4.1.2 *"), 4 << 22);
        assert_eq!(swap_chain_header_version("?"), 0xC0_1005);
        assert_eq!(swap_chain_header_version("3.0.1"), 0xC0_1005);
    }

    #[test]
    fn the_newest_swap_chain_unless_one_is_asked_for() {
        let offered = vec![(1u64, "3.1.6".to_owned())];
        assert_eq!(pick_swap_chain(&offered, None).map(|f| f.0), Some(1));
        assert_eq!(pick_swap_chain(&offered, Some("4.0")).map(|f| f.0), Some(1));
        let both = vec![(2u64, "4.0.1".to_owned()), (1u64, "3.1.6".to_owned())];
        assert_eq!(pick_swap_chain(&both, None).map(|f| f.0), Some(2));
        assert_eq!(pick_swap_chain(&both, Some("3.1")).map(|f| f.0), Some(1));
        assert!(pick_swap_chain(&[], None).is_none());
        assert_eq!(pick_pinned(&both, "3.1").map(|f| f.0), Some(1));
        assert!(pick_pinned(&both, "default").is_none());
        assert!(pick_pinned(&both, "").is_none());
    }

    #[test]
    fn hdr_is_half_floats_and_ten_bits_on_an_hdr_screen() {
        assert_eq!(transfer_and_luminance(DXGI_FORMAT_R16G16B16A16_FLOAT, false), (TRANSFER_SCRGB, [0.0, 80.0]));
        assert_eq!(transfer_and_luminance(DXGI_FORMAT_R10G10B10A2_UNORM, true), (TRANSFER_PQ, [0.0, 10000.0]));
        assert_eq!(transfer_and_luminance(DXGI_FORMAT_R10G10B10A2_UNORM, false), (TRANSFER_SRGB, [0.0, 0.0]));
        assert_eq!(transfer_and_luminance(DXGI_FORMAT_R8G8B8A8_UNORM, true), (TRANSFER_SRGB, [0.0, 0.0]));
        assert!(hdr_with(DXGI_FORMAT_R16G16B16A16_FLOAT, false));
        assert!(!hdr_with(DXGI_FORMAT_R10G10B10A2_UNORM, false));
        assert_eq!(flags(true, false, true, true), DEPTH_INVERTED | MOTION_VECTORS_AT_OUTPUT | HIGH_DYNAMIC_RANGE);
        assert_eq!(flags(false, true, false, false), MOTION_VECTORS_JITTERED);
    }

    #[test]
    fn the_picture_without_the_interface_only_at_the_buffers_size_and_format() {
        let f = DXGI_FORMAT_R8G8B8A8_UNORM;
        assert!(hudless_fits([1920, 1080], f, [1920, 1080], f));
        assert!(!hudless_fits([1280, 720], f, [1920, 1080], f));
        assert!(!hudless_fits([1920, 1080], DXGI_FORMAT_R10G10B10A2_UNORM, [1920, 1080], f));
    }
}
