//! Intel's XeSS super resolution in the place of the engine's upscaler (`upscaler = xess`): the third answer of [`super::dlss`] beside DLSS
//! and FSR. XeSS takes what DLSS takes (the picture, depth, motion vectors at the render size, the jitter in pixels, a reset), so a call is the
//! engine's description read as the DLSS path reads it and recorded by Intel's library into a list of ours where the call stands.
//!
//! The library is Intel's `libxess.dll` (XeSS SDK 2 and later, `xess.h`, `xess_d3d12.h`), looked for in the folder `LARP_XESS_PATH` names,
//! else `xess\` or `optiscaler\` beside the program, as XeSS frame generation's ([`super::xefg`]). Nothing loads it until XeSS is chosen. It
//! runs on any card with shader model 6.4 (the DP4a path off Intel's cards).
//!
//! What Intel's guide asks and how the engine gives it: inputs a program reads and the output one it writes (the states the FSR path turns them
//! to); the jitter in pixels as FidelityFX has it; motion from this frame to the one before in render pixels, scaled by `xessSetVelocityScale`
//! by the description's scale; the exposure as the inverse of the pre-exposure; the quality preset whose range of input sizes holds the
//! engine's largest render size against its output, and each call's own render size.
//!
//! Ported from larp (`crates/larp-gpu/src/xess.rs`, GPL-3.0-or-later), which has it from skuza-oss/vodka (b199bad00 and later).
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};

use windows::Win32::Graphics::Direct3D12::*;
use windows::core::Interface;

type Handle = *mut c_void;

#[repr(C)]
#[derive(Default, Clone, Copy)]
struct Version {
    major: u16,
    minor: u16,
    patch: u16,
    reserved: u16,
}

/// `xess_d3d12_init_params_t`.
#[repr(C)]
struct InitParams {
    output: [u32; 2],
    quality: i32,
    flags: u32,
    creation_node_mask: u32,
    visible_node_mask: u32,
    temp_buffer_heap: *mut c_void,
    buffer_heap_offset: u64,
    temp_texture_heap: *mut c_void,
    texture_heap_offset: u64,
    pipeline_library: *mut c_void,
}

/// `xess_d3d12_execute_params_t`.
#[repr(C)]
struct ExecuteParams {
    color: *mut c_void,
    velocity: *mut c_void,
    depth: *mut c_void,
    exposure_scale: *mut c_void,
    responsive_mask: *mut c_void,
    output: *mut c_void,
    jitter: [f32; 2],
    exposure: f32,
    reset_history: u32,
    input: [u32; 2],
    color_base: [u32; 2],
    velocity_base: [u32; 2],
    depth_base: [u32; 2],
    responsive_mask_base: [u32; 2],
    reserved0: [u32; 2],
    output_base: [u32; 2],
    descriptor_heap: *mut c_void,
    descriptor_heap_offset: u32,
}

const _: () = {
    assert!(size_of::<InitParams>() == 64);
    assert!(std::mem::offset_of!(InitParams, temp_buffer_heap) == 24);
    assert!(std::mem::offset_of!(ExecuteParams, jitter) == 48);
    assert!(std::mem::offset_of!(ExecuteParams, input) == 64);
    assert!(std::mem::offset_of!(ExecuteParams, descriptor_heap) == 120);
    assert!(size_of::<ExecuteParams>() == 136);
};

const SUCCESS: i32 = 0;

/// `xess_init_flags_t`.
const HIGH_RES_MV: u32 = 1 << 0;
const INVERTED_DEPTH: u32 = 1 << 1;
const EXPOSURE_SCALE_TEXTURE: u32 = 1 << 2;
const LDR_INPUT_COLOR: u32 = 1 << 6;
const JITTERED_MV: u32 = 1 << 7;
const ENABLE_AUTOEXPOSURE: u32 = 1 << 8;

/// The engine's create marks (`FFX_UPSCALE_ENABLE_*`).
const FFX_HDR: u32 = 1 << 0;
const FFX_DISPLAY_RESOLUTION_MV: u32 = 1 << 1;
const FFX_MV_JITTERED: u32 = 1 << 2;
const FFX_DEPTH_INVERTED: u32 = 1 << 3;
const FFX_AUTO_EXPOSURE: u32 = 1 << 5;

type GetVersion = unsafe extern "C" fn(*mut Version) -> i32;
type CreateContext = unsafe extern "C" fn(device: *mut c_void, context: *mut Handle) -> i32;
type BuildPipelines = unsafe extern "C" fn(Handle, library: *mut c_void, blocking: bool, flags: u32) -> i32;
type Init = unsafe extern "C" fn(Handle, *const InitParams) -> i32;
type Execute = unsafe extern "C" fn(Handle, list: *mut c_void, *const ExecuteParams) -> i32;
type DestroyContext = unsafe extern "C" fn(Handle) -> i32;
type SetPair = unsafe extern "C" fn(Handle, f32, f32) -> i32;
type SetOne = unsafe extern "C" fn(Handle, f32) -> i32;
type LogCallback = unsafe extern "C" fn(message: *const std::ffi::c_char, level: i32);
type SetLogging = unsafe extern "C" fn(Handle, level: i32, Option<LogCallback>) -> i32;

struct Api {
    create: CreateContext,
    build: BuildPipelines,
    init: Init,
    execute: Execute,
    destroy: DestroyContext,
    velocity_scale: SetPair,
    exposure_multiplier: SetOne,
    logging: SetLogging,
}

static API: OnceLock<Result<Api, String>> = OnceLock::new();
const LIBRARY: &str = "libxess.dll";

/// Whether XeSS is to be had: its library loaded, and this card takes a context of it. Loaded at the first question (when it is chosen).
pub(super) fn there() -> bool {
    api().is_some()
}

fn api() -> Option<&'static Api> {
    API.get_or_init(|| {
        let loaded = load();
        match &loaded {
            Ok(_) => {}
            Err(why) => {
                tracing::warn!("XeSS: not to be had, the engine's own upscaler instead: {why}");
                super::upscaler::missing(super::upscaler::Who::Xess, &why);
            }
        }
        loaded
    })
    .as_ref()
    .ok()
}

fn load() -> Result<Api, String> {
    use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LOAD_WITH_ALTERED_SEARCH_PATH, LoadLibraryExW};
    if let Some(why) = crate::system::optiscaler::keeps_xess_off() {
        return Err(why.into());
    }
    let device = super::card::get().map(|c| c.device.clone()).ok_or("there is no card yet")?;
    let path = super::xefg::folders()
        .into_iter()
        .map(|folder| folder.join(LIBRARY))
        .find(|file| file.is_file())
        .ok_or_else(|| format!("no {LIBRARY} in xess\\ or optiscaler\\ beside the program, nor in the folder LARP_XESS_PATH names"))?;
    let wide: Vec<u16> = std::os::windows::ffi::OsStrExt::encode_wide(path.as_os_str()).chain([0]).collect();
    // SAFETY: a text with an end. (What it needs is looked for beside it.)
    let module = unsafe { LoadLibraryExW(wide.as_ptr(), std::ptr::null_mut(), LOAD_WITH_ALTERED_SEARCH_PATH) };
    if module.is_null() {
        return Err(format!("{} cannot be loaded: {}", path.display(), std::io::Error::last_os_error()));
    }
    let export = |name: &std::ffi::CStr| {
        // SAFETY: a library that stays, a text with an end.
        unsafe { GetProcAddress(module, name.as_ptr().cast()) }.map(|f| f as usize).ok_or_else(|| format!("{LIBRARY} has no {}", name.to_string_lossy()))
    };
    // SAFETY: the library's exports, by its headers.
    let api = unsafe {
        Api {
            create: std::mem::transmute::<usize, CreateContext>(export(c"xessD3D12CreateContext")?),
            build: std::mem::transmute::<usize, BuildPipelines>(export(c"xessD3D12BuildPipelines")?),
            init: std::mem::transmute::<usize, Init>(export(c"xessD3D12Init")?),
            execute: std::mem::transmute::<usize, Execute>(export(c"xessD3D12Execute")?),
            destroy: std::mem::transmute::<usize, DestroyContext>(export(c"xessDestroyContext")?),
            velocity_scale: std::mem::transmute::<usize, SetPair>(export(c"xessSetVelocityScale")?),
            exposure_multiplier: std::mem::transmute::<usize, SetOne>(export(c"xessSetExposureMultiplier")?),
            logging: std::mem::transmute::<usize, SetLogging>(export(c"xessSetLoggingCallback")?),
        }
    };
    let mut version = Version::default();
    // SAFETY: the export, by its header; it writes the version.
    let said = unsafe { std::mem::transmute::<usize, GetVersion>(export(c"xessGetVersion")?)(&mut version) };
    let version = if said == SUCCESS { format!("{}.{}.{}", version.major, version.minor, version.patch) } else { "?".into() };
    // (A context made and let go: whether this card takes XeSS.)
    let mut probe: Handle = std::ptr::null_mut();
    // SAFETY: the card's device, and a place for the answer.
    let said = unsafe { (api.create)(device.as_raw(), &mut probe) };
    if said < SUCCESS || probe.is_null() {
        return Err(format!("XeSS {version} of {} takes no context on this card ({})", path.display(), result_name(said)));
    }
    // SAFETY: the context just made.
    unsafe { (api.destroy)(probe) };
    tracing::info!("XeSS: {version} of {}", path.display());
    Ok(api)
}

fn result_name(result: i32) -> String {
    let name = match result {
        1 => "warning: nonexisting folder",
        2 => "warning: old driver",
        0 => "success",
        -1 => "unsupported device",
        -2 => "unsupported driver",
        -3 => "uninitialized",
        -4 => "invalid argument",
        -5 => "device out of memory",
        -6 => "device error",
        -7 => "not implemented",
        -8 => "invalid context",
        -9 => "operation in progress",
        -10 => "unsupported",
        -11 => "cannot load library",
        -12 => "wrong call order",
        _ => "unknown",
    };
    format!("{result}, {name}")
}

/// What the library says, into the log.
unsafe extern "C" fn log(message: *const std::ffi::c_char, level: i32) {
    if message.is_null() {
        return;
    }
    // SAFETY: a text with an end, there for the call.
    let text = unsafe { std::ffi::CStr::from_ptr(message) }.to_string_lossy();
    if level >= 3 {
        tracing::error!("XeSS: {text}");
    } else {
        tracing::warn!("XeSS: {text}");
    }
}

/// `xess_quality_settings_t` for a ratio of output to render size: the preset whose range of input sizes holds it, the tightest first.
fn preset(ratio: f32) -> (i32, &'static str) {
    match ratio {
        r if r <= 1.01 => (106, "native anti-aliasing"),
        r if r <= 1.51 => (104, "ultra quality"),
        r if r <= 1.71 => (103, "quality"),
        r if r <= 2.01 => (102, "balanced"),
        r if r <= 2.31 => (101, "performance"),
        _ => (100, "ultra performance"),
    }
}

/// The init marks for the engine's create marks, with or without its exposure texture.
fn init_flags(ffx: u32, exposure_texture: bool) -> u32 {
    let mut flags = 0;
    for (on, flag) in [(ffx & FFX_HDR == 0, LDR_INPUT_COLOR), (ffx & FFX_DISPLAY_RESOLUTION_MV != 0, HIGH_RES_MV), (ffx & FFX_MV_JITTERED != 0, JITTERED_MV), (ffx & FFX_DEPTH_INVERTED != 0, INVERTED_DEPTH)] {
        if on {
            flags |= flag;
        }
    }
    flags | if exposure_texture && ffx & FFX_AUTO_EXPOSURE == 0 { EXPOSURE_SCALE_TEXTURE } else { ENABLE_AUTOEXPOSURE }
}

#[derive(Default)]
struct State {
    initialised: Option<u32>,
    velocity_scale: [f32; 2],
    exposure_multiplier: f32,
    /// A call since it was initialised: the first resets the history.
    evaluated: bool,
}

/// A context of the library's for one the engine made. Goes only when no list that recorded with it is still to run ([`super::dlss`] keeps it
/// long enough).
pub(super) struct Context {
    handle: Handle,
    state: Mutex<State>,
    /// The engine's create marks, largest render size and output size.
    flags: u32,
    max_render: [u32; 2],
    output: [u32; 2],
    quality: i32,
}

// SAFETY: the library's context, used under `state`'s lock alone.
unsafe impl Send for Context {}

impl Drop for Context {
    fn drop(&mut self) {
        if let Some(api) = api() {
            // SAFETY: a context the library made; nobody records with it any more.
            unsafe { (api.destroy)(self.handle) };
        }
    }
}

/// What a call gives XeSS. The textures read are at [`super::passes::Is::Read`], the output at [`super::passes::Is::Written`].
pub(super) struct Call<'a> {
    pub(super) color: &'a ID3D12Resource,
    pub(super) depth: &'a ID3D12Resource,
    pub(super) vectors: &'a ID3D12Resource,
    pub(super) exposure: Option<&'a ID3D12Resource>,
    pub(super) output: &'a ID3D12Resource,
    pub(super) jitter: [f32; 2],
    pub(super) vectors_scale: [f32; 2],
    pub(super) render: [u32; 2],
    pub(super) upscale: [u32; 2],
    pub(super) pre_exposure: f32,
    pub(super) reset: bool,
}

impl Context {
    /// For the engine's description of an upscaler (marks at 0x10, the largest render size at 0x14, the output at 0x1C): its programs are
    /// made now, before the first frame needs them.
    ///
    /// # Safety
    /// `desc` is the engine's description of an upscaler.
    pub(super) unsafe fn new(device: &ID3D12Device, desc: *const u8) -> Result<Context, String> {
        let api = api().ok_or("it is not there")?;
        // SAFETY: by contract.
        let read = |at: usize| unsafe { desc.add(at).cast::<u32>().read_unaligned() };
        let (flags, max_render, output) = (read(0x10), [read(0x14), read(0x18)], [read(0x1C), read(0x20)]);
        let ratio = (output[0] as f32 / max_render[0].max(1) as f32).max(output[1] as f32 / max_render[1].max(1) as f32);
        let (quality, named) = preset(ratio);
        let mut handle: Handle = std::ptr::null_mut();
        // SAFETY: the card's device, and a place for the answer.
        let said = unsafe { (api.create)(device.as_raw(), &mut handle) };
        if said < SUCCESS || handle.is_null() {
            return Err(format!("the library refuses a context ({})", result_name(said)));
        }
        // SAFETY: the context just made; a function that lives as long as the program.
        unsafe { (api.logging)(handle, 2, Some(log)) };
        let began = std::time::Instant::now();
        // SAFETY: as above; no pipeline library.
        let built = unsafe { (api.build)(handle, std::ptr::null_mut(), true, init_flags(flags, flags & FFX_AUTO_EXPOSURE == 0)) };
        tracing::info!("XeSS: made for at most {max_render:?} to {output:?}, marks {flags:#x}, {named}; its programs in {} ms ({})", began.elapsed().as_millis(), result_name(built));
        Ok(Context { handle, state: Mutex::new(State::default()), flags, max_render, output, quality })
    }

    /// Records it on `list`.
    ///
    /// # Safety
    /// `list` is open and ours; what `c` names lives until it has run, as does this context.
    pub(super) unsafe fn record(&self, list: &ID3D12GraphicsCommandList7, c: &Call) -> Result<(), String> {
        let api = api().ok_or("it is not there")?;
        if c.upscale != self.output || c.render[0] > self.max_render[0] || c.render[1] > self.max_render[1] {
            return Err(format!("a call of {:?} to {:?}, where it was made for at most {:?} to {:?}", c.render, c.upscale, self.max_render, self.output));
        }
        let mut s = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let flags = match s.initialised {
            Some(flags) => flags,
            None => {
                let flags = init_flags(self.flags, c.exposure.is_some());
                let params = InitParams {
                    output: self.output,
                    quality: self.quality,
                    flags,
                    creation_node_mask: 1,
                    visible_node_mask: 1,
                    temp_buffer_heap: std::ptr::null_mut(),
                    buffer_heap_offset: 0,
                    temp_texture_heap: std::ptr::null_mut(),
                    texture_heap_offset: 0,
                    pipeline_library: std::ptr::null_mut(),
                };
                // SAFETY: a context of the library's, and what lives for the call.
                let said = unsafe { (api.init)(self.handle, &params) };
                if said < SUCCESS {
                    return Err(format!("it is not initialised ({})", result_name(said)));
                }
                tracing::info!("XeSS: initialised with marks {flags:#x}");
                s.initialised = Some(flags);
                flags
            }
        };
        let scale = c.vectors_scale.map(|v| if v == 0.0 { 1.0 } else { v });
        if s.velocity_scale != scale {
            // SAFETY: an initialised context.
            unsafe { (api.velocity_scale)(self.handle, scale[0], scale[1]) };
            s.velocity_scale = scale;
        }
        let multiplier = if c.pre_exposure.is_finite() && c.pre_exposure > 0.0 { 1.0 / c.pre_exposure } else { 1.0 };
        if s.exposure_multiplier != multiplier {
            // SAFETY: as above.
            unsafe { (api.exposure_multiplier)(self.handle, multiplier) };
            s.exposure_multiplier = multiplier;
        }
        let exposure = match (flags & EXPOSURE_SCALE_TEXTURE != 0, c.exposure) {
            (true, Some(e)) => e.as_raw(),
            (true, None) => return Err("a call without the exposure texture it was initialised with".into()),
            (false, _) => std::ptr::null_mut(),
        };
        let params = ExecuteParams {
            color: c.color.as_raw(),
            velocity: c.vectors.as_raw(),
            depth: c.depth.as_raw(),
            exposure_scale: exposure,
            responsive_mask: std::ptr::null_mut(),
            output: c.output.as_raw(),
            jitter: c.jitter,
            exposure: 1.0,
            reset_history: u32::from(c.reset || !s.evaluated),
            input: c.render,
            color_base: [0, 0],
            velocity_base: [0, 0],
            depth_base: [0, 0],
            responsive_mask_base: [0, 0],
            reserved0: [0, 0],
            output_base: [0, 0],
            descriptor_heap: std::ptr::null_mut(),
            descriptor_heap_offset: 0,
        };
        // SAFETY: an initialised context, an open list of ours, and live textures in the states the library asks.
        let said = unsafe { (api.execute)(self.handle, list.as_raw(), &params) };
        if said < SUCCESS {
            static SAID: AtomicBool = AtomicBool::new(false);
            if !SAID.swap(true, Relaxed) {
                tracing::warn!("XeSS: a picture is refused ({}; said once)", result_name(said));
            }
            return Err(format!("the library refuses a picture ({})", result_name(said)));
        }
        s.evaluated = true;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_hold_the_engine_s_ratios() {
        assert_eq!(preset(1.0).0, 106);
        assert_eq!(preset(1.5).0, 104);
        assert_eq!(preset(1.0 / 0.58).0, 102);
        assert_eq!(preset(2.0).0, 102);
        assert_eq!(preset(3.0).0, 100);
    }

    #[test]
    fn marks_follow_the_engine_s() {
        // 0x29: HDR, inverted depth, auto exposure.
        assert_eq!(init_flags(0x29, false), INVERTED_DEPTH | ENABLE_AUTOEXPOSURE);
        assert_eq!(init_flags(0x29, true), INVERTED_DEPTH | ENABLE_AUTOEXPOSURE);
        assert_eq!(init_flags(FFX_DEPTH_INVERTED, true), LDR_INPUT_COLOR | INVERTED_DEPTH | EXPOSURE_SCALE_TEXTURE);
        assert_eq!(init_flags(FFX_DISPLAY_RESOLUTION_MV | FFX_MV_JITTERED | FFX_HDR, false), HIGH_RES_MV | JITTERED_MV | ENABLE_AUTOEXPOSURE);
    }
}
