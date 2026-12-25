//! larp's own frame generation from the engine's motion vectors and depth (`frame_generator = mvfg`): neither NVIDIA's nor AMD's library, so it
//! runs on any card, and it makes one to five pictures to each of the engine's frames (2x to 6x). Our pacer shows them as it does DLSS's and
//! FSR's (`screen_generated.rs`).
//!
//! B's texels (the frame now) are carried to the time being made (the nearest wins a place); the gaps that leaves get their motion from a
//! pyramid fill checked against A's (the frame before) own motion; and each pixel is taken from A and B where both see it, from the one that
//! does where only one does, and from the same place in both where the engine's motion does not describe what is shown. The rules were tuned
//! against real frames (`shaders/mvfg.hlsl` says where from).
//!
//! It is given what FSR's generation is given and keeps the rest itself: the frame before's picture, depth and motion vectors, copied at the
//! end of each generation into textures of its own. The first frame, and one after a reset, has no frame before: what is made is B. The passes
//! are recorded on the pacer's list with a root signature, programs (`shaders/mvfg_*.dxil`, built with dxc) and a heap of their own.
//!
//! larp's interface pass (the interface put back over pictures made of ones that have it) is not needed here: the engine's interface is a
//! plane of its own that the pacer lays over every picture. Ported from larp (`crates/larp-gpu/src/mvfg.rs`, GPL-3.0-or-later).
use std::mem::ManuallyDrop;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};

use windows::Win32::Graphics::Direct3D::ID3DBlob;
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::core::Interface;

use crate::d3d::err;

/// The most pictures made to one of the engine's frames.
pub(super) const MOST: u32 = 5;
/// Pyramid levels below the render size (seven textures in all).
const LEVELS: usize = 6;
/// Views in one generated picture's table: t0-t5, then u0 (dilated motion), u1 (keys), u2-u8 (the levels), u9 (the picture made).
const TABLE: u32 = 16;
const SRVS: u32 = 6;
/// Tables in the ring. The depth pass has a ring of its own after it.
const TABLES: u32 = 96;
const DEPTH_TABLE: u32 = 2;
/// The constants' words (`Constants` in the program).
const CONSTANTS: u32 = 16;
const DEPTH_CONSTANTS: u32 = 4;

/// The passes, by the program's PASS number.
const CLEAR: usize = 0;
const PREP: usize = 1;
const KEYS: usize = 2;
const SCATTER: usize = 3;
const DOWN: usize = 4;
const UP: usize = 5;
const RESOLVE: usize = 6;
/// (PASS 8.)
const TIE: usize = 7;
const CODE: [&[u8]; 8] = [
    include_bytes!("../../shaders/mvfg_0.dxil"),
    include_bytes!("../../shaders/mvfg_1.dxil"),
    include_bytes!("../../shaders/mvfg_2.dxil"),
    include_bytes!("../../shaders/mvfg_3.dxil"),
    include_bytes!("../../shaders/mvfg_4.dxil"),
    include_bytes!("../../shaders/mvfg_5.dxil"),
    include_bytes!("../../shaders/mvfg_6.dxil"),
    include_bytes!("../../shaders/mvfg_8.dxil"),
];
const DEPTH_CODE: &[u8] = include_bytes!("../../shaders/mvfg_depth.dxil");

// The program's flags.
const F_DEPTH_INVERTED: u32 = 1;
const F_HDR: u32 = 2;
const F_SHOW_B: u32 = 4;

/// Two words a render texel: score, and the winner's index.
fn key_buffer_elements(render: [u32; 2]) -> u64 {
    u64::from(render[0].max(1)) * u64::from(render[1].max(1)) * 2
}

/// The size of the pyramid's `level` for a frame of `render`.
fn active_mip_size(render: [u32; 2], level: u32) -> [u32; 2] {
    let r = [render[0].max(1), render[1].max(1)];
    if level == 0 {
        return r;
    }
    let step = 1u32 << level;
    [r[0].div_ceil(step).max(1), r[1].div_ceil(step).max(1)]
}

/// Rules turned off for comparing (`LARP_MVFG_OFF`, names separated by commas: nogap, noedge, noshade, nocore, noboth, nofringe; `mvflip`
/// for vectors that point the other way), as the program's flags.
fn switches_of(list: &str) -> u32 {
    list.split(',')
        .map(str::trim)
        .map(|name| match name {
            "nogap" => 8,
            "noedge" => 16,
            "noshade" => 32,
            "nocore" => 64,
            "noboth" => 128,
            "mvflip" => 256,
            "nofringe" => 0x8000_0000,
            _ => 0,
        })
        .fold(0, |all, f| all | f)
}

fn switches() -> u32 {
    static FLAGS: OnceLock<u32> = OnceLock::new();
    *FLAGS.get_or_init(|| {
        let Ok(list) = std::env::var("LARP_MVFG_OFF") else { return 0 };
        let flags = switches_of(&list);
        if flags != 0 {
            tracing::info!("MVFG: rules off by LARP_MVFG_OFF={list} ({flags:#x})");
        }
        flags
    })
}

/// `Constants` in the program.
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Constants {
    rsz: [u32; 2],
    rsz_a: [u32; 2],
    osz: [u32; 2],
    vscale: [f32; 2],
    vscale_a: [f32; 2],
    t: f32,
    level: u32,
    flags: u32,
    near: f32,
    far: f32,
    pad: u32,
}
const _: () = assert!(size_of::<Constants>() == CONSTANTS as usize * 4);

/// A motion multiplier from the grid of the frame it came from to the frame now's: A's and B's motion are compared in B's render pixels.
fn motion_scale_to_render_grid(scale: [f32; 2], source: [u32; 2], target: [u32; 2]) -> [f32; 2] {
    if source == target {
        return scale;
    }
    [scale[0] * target[0] as f32 / source[0].max(1) as f32, scale[1] * target[1] as f32 / source[1].max(1) as f32]
}

/// A format a program reads a texture of `format` through: depth and typeless ones by their data.
fn read_format(format: DXGI_FORMAT) -> DXGI_FORMAT {
    match format {
        DXGI_FORMAT_D32_FLOAT | DXGI_FORMAT_R32_TYPELESS => DXGI_FORMAT_R32_FLOAT,
        DXGI_FORMAT_D32_FLOAT_S8X24_UINT | DXGI_FORMAT_R32G8X24_TYPELESS => DXGI_FORMAT_R32_FLOAT_X8X24_TYPELESS,
        DXGI_FORMAT_D24_UNORM_S8_UINT | DXGI_FORMAT_R24G8_TYPELESS => DXGI_FORMAT_R24_UNORM_X8_TYPELESS,
        DXGI_FORMAT_D16_UNORM | DXGI_FORMAT_R16_TYPELESS => DXGI_FORMAT_R16_UNORM,
        DXGI_FORMAT_R16G16_TYPELESS => DXGI_FORMAT_R16G16_FLOAT,
        DXGI_FORMAT_R32G32_TYPELESS => DXGI_FORMAT_R32G32_FLOAT,
        DXGI_FORMAT_R16G16B16A16_TYPELESS => DXGI_FORMAT_R16G16B16A16_FLOAT,
        DXGI_FORMAT_R8G8B8A8_TYPELESS => DXGI_FORMAT_R8G8B8A8_UNORM,
        DXGI_FORMAT_B8G8R8A8_TYPELESS => DXGI_FORMAT_B8G8R8A8_UNORM,
        DXGI_FORMAT_R10G10B10A2_TYPELESS => DXGI_FORMAT_R10G10B10A2_UNORM,
        other => other,
    }
}

/// A format the pictures made are written through (no sRGB storage).
fn write_format(format: DXGI_FORMAT) -> DXGI_FORMAT {
    match read_format(format) {
        DXGI_FORMAT_R8G8B8A8_UNORM_SRGB => DXGI_FORMAT_R8G8B8A8_UNORM,
        DXGI_FORMAT_B8G8R8A8_UNORM_SRGB => DXGI_FORMAT_B8G8R8A8_UNORM,
        other => other,
    }
}

// ---- The barriers ------------------------------------------------------------------------------------------------------------------------

/// How a texture lies in our list.
#[derive(Clone, Copy)]
enum At {
    /// Between lists ([`super::generate::Lie::Home`]).
    Home,
    /// Programs read it ([`super::generate::Lie::Read`]).
    Read,
    /// Programs write it ([`super::generate::Lie::Written`]).
    Written,
    CopyFrom,
    CopyTo,
}

impl At {
    fn api(self) -> (D3D12_BARRIER_SYNC, D3D12_BARRIER_ACCESS, D3D12_BARRIER_LAYOUT) {
        match self {
            At::Home => (D3D12_BARRIER_SYNC_ALL, D3D12_BARRIER_ACCESS_COMMON, D3D12_BARRIER_LAYOUT_COMMON),
            At::Read => (D3D12_BARRIER_SYNC_COMPUTE_SHADING, D3D12_BARRIER_ACCESS_SHADER_RESOURCE, D3D12_BARRIER_LAYOUT_SHADER_RESOURCE),
            At::Written => (D3D12_BARRIER_SYNC_COMPUTE_SHADING, D3D12_BARRIER_ACCESS_UNORDERED_ACCESS, D3D12_BARRIER_LAYOUT_UNORDERED_ACCESS),
            At::CopyFrom => (D3D12_BARRIER_SYNC_COPY, D3D12_BARRIER_ACCESS_COPY_SOURCE, D3D12_BARRIER_LAYOUT_COPY_SOURCE),
            At::CopyTo => (D3D12_BARRIER_SYNC_COPY, D3D12_BARRIER_ACCESS_COPY_DEST, D3D12_BARRIER_LAYOUT_COPY_DEST),
        }
    }
}

/// # Safety
/// An open list; the textures lie as `from` says, and live until it has run.
unsafe fn turn(list: &ID3D12GraphicsCommandList7, textures: &[&ID3D12Resource], from: At, to: At) {
    let ((sync, access, layout), (next, wants, then)) = (from.api(), to.api());
    let all: Vec<_> = textures
        .iter()
        .map(|t| D3D12_TEXTURE_BARRIER {
            SyncBefore: sync,
            SyncAfter: next,
            AccessBefore: access,
            AccessAfter: wants,
            LayoutBefore: layout,
            LayoutAfter: then,
            // SAFETY: a borrowed pointer the barrier never releases.
            pResource: unsafe { std::mem::transmute_copy(*t) },
            Subresources: D3D12_BARRIER_SUBRESOURCE_RANGE { IndexOrFirstMipLevel: u32::MAX, ..Default::default() },
            Flags: D3D12_TEXTURE_BARRIER_FLAG_NONE,
        })
        .collect();
    let group = D3D12_BARRIER_GROUP { Type: D3D12_BARRIER_TYPE_TEXTURE, NumBarriers: all.len() as u32, Anonymous: D3D12_BARRIER_GROUP_0 { pTextureBarriers: all.as_ptr() } };
    // SAFETY: the caller's.
    unsafe { list.Barrier(&[group]) };
}

/// What one pass wrote, the next reads or writes (every one of ours, texture and buffer).
///
/// # Safety
/// An open list.
unsafe fn written(list: &ID3D12GraphicsCommandList7) {
    let one = D3D12_GLOBAL_BARRIER {
        SyncBefore: D3D12_BARRIER_SYNC_COMPUTE_SHADING,
        SyncAfter: D3D12_BARRIER_SYNC_COMPUTE_SHADING,
        AccessBefore: D3D12_BARRIER_ACCESS_UNORDERED_ACCESS,
        AccessAfter: D3D12_BARRIER_ACCESS_UNORDERED_ACCESS,
    };
    let group = D3D12_BARRIER_GROUP { Type: D3D12_BARRIER_TYPE_GLOBAL, NumBarriers: 1, Anonymous: D3D12_BARRIER_GROUP_0 { pGlobalBarriers: &one } };
    // SAFETY: the caller's.
    unsafe { list.Barrier(&[group]) };
}

// ---- What is made once ---------------------------------------------------------------------------------------------------------------------

/// The root signatures, the programs and the heap, made once for the run.
struct Shared {
    root: ID3D12RootSignature,
    depth_root: ID3D12RootSignature,
    pipelines: Vec<ID3D12PipelineState>,
    depth: ID3D12PipelineState,
    views: ID3D12DescriptorHeap,
    cpu: usize,
    gpu: u64,
    step: u32,
    next: AtomicU32,
}

// SAFETY: D3D12's objects are free-threaded.
unsafe impl Send for Shared {}
// SAFETY: as above.
unsafe impl Sync for Shared {}

fn shared(device: &ID3D12Device) -> Result<&'static Shared, String> {
    static SHARED: OnceLock<Result<Shared, String>> = OnceLock::new();
    SHARED.get_or_init(|| Shared::new(device)).as_ref().map_err(Clone::clone)
}

/// A root signature of `constants` words at b0 and a table of `srvs` views read from t0 and `uavs` written from u0; at s0 a sampler that goes
/// evenly from texel to texel and stops at the edges. (Version 1.0: the views may change until the list runs.)
fn root(device: &ID3D12Device, constants: u32, srvs: u32, uavs: u32) -> Result<ID3D12RootSignature, String> {
    let srv = D3D12_DESCRIPTOR_RANGE { RangeType: D3D12_DESCRIPTOR_RANGE_TYPE_SRV, NumDescriptors: srvs, ..Default::default() };
    let uav = D3D12_DESCRIPTOR_RANGE { RangeType: D3D12_DESCRIPTOR_RANGE_TYPE_UAV, NumDescriptors: uavs, OffsetInDescriptorsFromTableStart: srvs, ..Default::default() };
    let ranges = [srv, uav];
    let parameters = [
        D3D12_ROOT_PARAMETER {
            ParameterType: D3D12_ROOT_PARAMETER_TYPE_32BIT_CONSTANTS,
            Anonymous: D3D12_ROOT_PARAMETER_0 { Constants: D3D12_ROOT_CONSTANTS { Num32BitValues: constants, ..Default::default() } },
            ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL,
        },
        D3D12_ROOT_PARAMETER {
            ParameterType: D3D12_ROOT_PARAMETER_TYPE_DESCRIPTOR_TABLE,
            Anonymous: D3D12_ROOT_PARAMETER_0 { DescriptorTable: D3D12_ROOT_DESCRIPTOR_TABLE { NumDescriptorRanges: 2, pDescriptorRanges: ranges.as_ptr() } },
            ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL,
        },
    ];
    let sampler = D3D12_STATIC_SAMPLER_DESC {
        Filter: D3D12_FILTER_MIN_MAG_MIP_LINEAR,
        AddressU: D3D12_TEXTURE_ADDRESS_MODE_CLAMP,
        AddressV: D3D12_TEXTURE_ADDRESS_MODE_CLAMP,
        AddressW: D3D12_TEXTURE_ADDRESS_MODE_CLAMP,
        ComparisonFunc: D3D12_COMPARISON_FUNC_NEVER,
        MaxLOD: f32::MAX,
        ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL,
        ..Default::default()
    };
    let desc = D3D12_ROOT_SIGNATURE_DESC { NumParameters: 2, pParameters: parameters.as_ptr(), NumStaticSamplers: 1, pStaticSamplers: &sampler, Flags: D3D12_ROOT_SIGNATURE_FLAG_NONE };
    // SAFETY: a description of live parts; the blob's bytes are used before it goes.
    unsafe {
        let mut blob: Option<ID3DBlob> = None;
        D3D12SerializeRootSignature(&desc, D3D_ROOT_SIGNATURE_VERSION_1, &mut blob, None).map_err(err("MVFG's root signature"))?;
        let blob = blob.ok_or("no root signature for MVFG")?;
        let bytes = std::slice::from_raw_parts(blob.GetBufferPointer().cast::<u8>(), blob.GetBufferSize());
        device.CreateRootSignature(0, bytes).map_err(err("MVFG's root signature"))
    }
}

fn pipeline(device: &ID3D12Device, root: &ID3D12RootSignature, code: &[u8]) -> Result<ID3D12PipelineState, String> {
    let mut desc = D3D12_COMPUTE_PIPELINE_STATE_DESC {
        pRootSignature: ManuallyDrop::new(Some(root.clone())),
        CS: D3D12_SHADER_BYTECODE { pShaderBytecode: code.as_ptr().cast(), BytecodeLength: code.len() },
        ..Default::default()
    };
    // SAFETY: a description that lives for the call, with a program of ours.
    let made = unsafe { device.CreateComputePipelineState(&desc) };
    // SAFETY: the reference taken above, once.
    unsafe { ManuallyDrop::drop(&mut desc.pRootSignature) };
    made.map_err(err("a pass of MVFG"))
}

impl Shared {
    fn new(device: &ID3D12Device) -> Result<Shared, String> {
        let root = root(device, CONSTANTS, SRVS, TABLE - SRVS)?;
        let depth_root = root_depth(device)?;
        let pipelines = CODE.iter().map(|code| pipeline(device, &root, code)).collect::<Result<Vec<_>, _>>()?;
        let depth = pipeline(device, &depth_root, DEPTH_CODE)?;
        let kind = D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV;
        let heap = D3D12_DESCRIPTOR_HEAP_DESC { Type: kind, NumDescriptors: (TABLE + DEPTH_TABLE) * TABLES, Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE, NodeMask: 0 };
        // SAFETY: a plain creation and plain questions.
        unsafe {
            let views: ID3D12DescriptorHeap = device.CreateDescriptorHeap(&heap).map_err(err("MVFG's views"))?;
            Ok(Shared {
                cpu: views.GetCPUDescriptorHandleForHeapStart().ptr,
                gpu: views.GetGPUDescriptorHandleForHeapStart().ptr,
                step: device.GetDescriptorHandleIncrementSize(kind),
                views,
                root,
                depth_root,
                pipelines,
                depth,
                next: AtomicU32::new(0),
            })
        }
    }
}

fn root_depth(device: &ID3D12Device) -> Result<ID3D12RootSignature, String> {
    root(device, DEPTH_CONSTANTS, 1, 1)
}

/// A texture or buffer of ours, lying as `layout` says (buffers: none).
fn made(device: &ID3D12Device, desc: &D3D12_RESOURCE_DESC1, layout: D3D12_BARRIER_LAYOUT, what: &str) -> Result<ID3D12Resource, String> {
    let device: ID3D12Device10 = device.cast().map_err(err("a device that knows layouts"))?;
    let heap = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() };
    let mut made = None;
    // SAFETY: a plain creation; the descriptions live for the call.
    unsafe { device.CreateCommittedResource3(&heap, D3D12_HEAP_FLAG_NONE, desc, layout, None, None, None, &mut made) }.map_err(|e| format!("MVFG: {what}: {e}"))?;
    made.ok_or_else(|| format!("MVFG: no {what}"))
}

fn texture_desc(size: [u32; 2], format: DXGI_FORMAT, flags: D3D12_RESOURCE_FLAGS) -> D3D12_RESOURCE_DESC1 {
    super::generate::plain([size[0].max(1), size[1].max(1)], format, flags)
}

// ---- The frame before ----------------------------------------------------------------------------------------------------------------------

/// The frame before: our copies of its picture, depth and motion vectors, the part of the latter in use and their scale; `valid` once a
/// generation has copied them.
struct History<T = ID3D12Resource> {
    picture: T,
    inputs: Option<[T; 2]>,
    render: [u32; 2],
    vectors_scale: [f32; 2],
    valid: bool,
}

impl<T> History<T> {
    /// Copies of the frame's depth and motion vectors like `depth` and `vectors` (made anew when they are of another kind: what they replace,
    /// which the list keeps), and whether there is no frame before to make pictures between.
    fn prepare_inputs(
        &mut self,
        [depth, vectors]: [D3D12_RESOURCE_DESC; 2],
        reset: bool,
        describe: impl Fn(&T) -> D3D12_RESOURCE_DESC,
        mut make: impl FnMut(&D3D12_RESOURCE_DESC, &str) -> Result<T, String>,
    ) -> Result<(Option<[T; 2]>, bool), String> {
        let like = |mut d: D3D12_RESOURCE_DESC| {
            d.Alignment = 0;
            d.Flags &= D3D12_RESOURCE_FLAG_ALLOW_DEPTH_STENCIL;
            d
        };
        let fits = |ours: &T, source: D3D12_RESOURCE_DESC| {
            let copy = describe(ours);
            (copy.Dimension, copy.Width, copy.Height, copy.DepthOrArraySize, copy.MipLevels, copy.Format, copy.SampleDesc)
                == (source.Dimension, source.Width, source.Height, source.DepthOrArraySize, source.MipLevels, source.Format, source.SampleDesc)
        };
        let replaced = if self.inputs.as_ref().is_some_and(|[d, v]| fits(d, depth) && fits(v, vectors)) {
            None
        } else {
            self.replace_inputs(make(&like(depth), "the depth before")?, make(&like(vectors), "the motion vectors before")?)
        };
        // (A reset reads nothing of the frame before, and still copies both for the next.)
        Ok((replaced, !self.valid || reset))
    }

    fn replace_inputs(&mut self, depth: T, vectors: T) -> Option<[T; 2]> {
        self.valid = false;
        self.inputs.replace([depth, vectors])
    }
}

fn desc1(d: &D3D12_RESOURCE_DESC) -> D3D12_RESOURCE_DESC1 {
    D3D12_RESOURCE_DESC1 {
        Dimension: d.Dimension,
        Alignment: d.Alignment,
        Width: d.Width,
        Height: d.Height,
        DepthOrArraySize: d.DepthOrArraySize,
        MipLevels: d.MipLevels,
        Format: d.Format,
        SampleDesc: d.SampleDesc,
        Layout: d.Layout,
        Flags: d.Flags,
        ..Default::default()
    }
}

// ---- A context --------------------------------------------------------------------------------------------------------------------------

/// What one generation is given. The textures read are at [`super::generate::Lie::Read`], the pictures made at
/// [`super::generate::Lie::Written`]; each is left so.
pub(super) struct Frame<'a> {
    pub(super) depth: &'a ID3D12Resource,
    pub(super) vectors: &'a ID3D12Resource,
    /// The engine's picture without the interface, and where the pictures made go.
    pub(super) picture: &'a ID3D12Resource,
    pub(super) outputs: &'a [ID3D12Resource],
    pub(super) size: [u32; 2],
    pub(super) format: DXGI_FORMAT,
    /// The motion grid, and the part of the depth in use: alike unless the motion vectors are at the window's size.
    pub(super) render: [u32; 2],
    pub(super) depth_size: [u32; 2],
    pub(super) vectors_scale: [f32; 2],
    /// The two planes, in the engine's order.
    pub(super) planes: [f32; 2],
    pub(super) depth_inverted: bool,
    pub(super) reset: bool,
}

/// For pictures of one size and format, from frames of one render size at the most.
pub(super) struct Context {
    device: ID3D12Device,
    pub(super) of: ([u32; 2], DXGI_FORMAT, [u32; 2]),
    scaled_depth: Mutex<Option<ID3D12Resource>>,
    dilated: ID3D12Resource,
    keys: ID3D12Resource,
    levels: Vec<ID3D12Resource>,
    level_size: Vec<[u32; 2]>,
    history: Mutex<History>,
}

// SAFETY: D3D12's objects are free-threaded; the history is behind its lock.
unsafe impl Send for Context {}
// SAFETY: as above.
unsafe impl Sync for Context {}

impl Context {
    /// A context for pictures of `size` and `format`, from frames of `render` at the most.
    pub(super) fn make(device: &ID3D12Device, size: [u32; 2], format: DXGI_FORMAT, render: [u32; 2]) -> Result<Context, String> {
        shared(device)?;
        let uav = D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS;
        let written = D3D12_BARRIER_LAYOUT_UNORDERED_ACCESS;
        let dilated = made(device, &texture_desc(render, DXGI_FORMAT_R16G16B16A16_FLOAT, uav), written, "the dilated motion")?;
        let keys_desc = D3D12_RESOURCE_DESC1 {
            Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
            Width: key_buffer_elements(render) * 4,
            Height: 1,
            DepthOrArraySize: 1,
            MipLevels: 1,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
            Flags: uav,
            ..Default::default()
        };
        let keys = made(device, &keys_desc, D3D12_BARRIER_LAYOUT_UNDEFINED, "the scatter keys")?;
        let level_size: Vec<_> = (0..=LEVELS as u32).map(|l| active_mip_size(render, l)).collect();
        let levels = level_size.iter().map(|&s| made(device, &texture_desc(s, DXGI_FORMAT_R16G16B16A16_FLOAT, uav), written, "a motion level")).collect::<Result<_, _>>()?;
        let picture = made(device, &texture_desc(size, format, D3D12_RESOURCE_FLAG_NONE), D3D12_BARRIER_LAYOUT_COMMON, "the picture before")?;
        tracing::info!("MVFG: made for {size:?} of format {} from {render:?}", format.0);
        Ok(Context {
            device: device.clone(),
            of: (size, format, render),
            scaled_depth: Mutex::new(None),
            dilated,
            keys,
            levels,
            level_size,
            history: Mutex::new(History { picture, inputs: None, render: [0, 0], vectors_scale: [0.0, 0.0], valid: false }),
        })
    }

    /// Records the pictures between the frame before and `f`'s, at even steps. What it returns (copies it replaced) is kept with the list.
    ///
    /// # Safety
    /// `list` is open; all named lives, as does the context, until it has run.
    pub(super) unsafe fn generate(&self, list: &ID3D12GraphicsCommandList7, f: &Frame) -> Result<Option<[ID3D12Resource; 2]>, String> {
        if f.render.contains(&0) || f.depth_size.contains(&0) {
            return Err(format!("motion {:?} and depth {:?} must not be empty", f.render, f.depth_size));
        }
        let (size, format, render) = self.of;
        if f.size != size || f.format != format || f.render[0] > render[0] || f.render[1] > render[1] {
            return Err(format!("the frame ({:?} of format {}, from {:?}) does not fit the context", f.size, f.format.0, f.render));
        }
        let count = f.outputs.len().min(MOST as usize);
        if count == 0 {
            return Ok(None);
        }
        let device = &self.device;
        let shared = shared(device)?;
        let scale_depth = f.depth_size != f.render;
        let mut scaled = self.scaled_depth.lock().unwrap_or_else(|e| e.into_inner());
        if scale_depth && scaled.is_none() {
            *scaled = Some(made(device, &texture_desc(render, DXGI_FORMAT_R32_FLOAT, D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS), D3D12_BARRIER_LAYOUT_COMMON, "the depth on the motion grid")?);
        }
        let depth = if scale_depth { scaled.as_ref().ok_or("no depth on the motion grid")? } else { f.depth };
        let mut history = self.history.lock().unwrap_or_else(|e| e.into_inner());
        // SAFETY: plain questions about live textures.
        let describe = |r: &ID3D12Resource| unsafe { r.GetDesc() };
        let (replaced, show_b) =
            history.prepare_inputs([describe(depth), describe(f.vectors)], f.reset, describe, |d, what| made(device, &desc1(d), D3D12_BARRIER_LAYOUT_COMMON, what))?;
        let Some([depth_a, vectors_a]) = history.inputs.as_ref() else { return Err("no copies of the frame before".into()) };
        let mut flags = switches();
        if f.depth_inverted {
            flags |= F_DEPTH_INVERTED;
        }
        if read_format(f.format) == DXGI_FORMAT_R16G16B16A16_FLOAT {
            flags |= F_HDR;
        }
        if show_b {
            flags |= F_SHOW_B;
        }
        let a_render = if history.valid { history.render } else { f.render };
        let a_scale = if history.valid { history.vectors_scale } else { f.vectors_scale };
        let base = Constants {
            rsz: f.render,
            rsz_a: a_render,
            osz: f.size,
            vscale: f.vectors_scale,
            vscale_a: motion_scale_to_render_grid(a_scale, a_render, f.render),
            t: 0.5,
            level: 0,
            flags,
            near: f.planes[0],
            far: f.planes[1],
            pad: 0,
        };
        let format_of = |r: &ID3D12Resource| describe(r).Format;
        // SAFETY: views of live textures in slots of our heap.
        let srv = |r: &ID3D12Resource, format: DXGI_FORMAT, at: D3D12_CPU_DESCRIPTOR_HANDLE| unsafe {
            let desc = D3D12_SHADER_RESOURCE_VIEW_DESC {
                Format: read_format(format),
                ViewDimension: D3D12_SRV_DIMENSION_TEXTURE2D,
                Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
                Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 { Texture2D: D3D12_TEX2D_SRV { MipLevels: 1, ..Default::default() } },
            };
            device.CreateShaderResourceView(r, Some(&desc), at)
        };
        // SAFETY: as above.
        let uav = |r: &ID3D12Resource, format: DXGI_FORMAT, at: D3D12_CPU_DESCRIPTOR_HANDLE| unsafe {
            let desc = D3D12_UNORDERED_ACCESS_VIEW_DESC {
                Format: format,
                ViewDimension: D3D12_UAV_DIMENSION_TEXTURE2D,
                Anonymous: D3D12_UNORDERED_ACCESS_VIEW_DESC_0 { Texture2D: D3D12_TEX2D_UAV::default() },
            };
            device.CreateUnorderedAccessView(r, None::<&ID3D12Resource>, Some(&desc), at)
        };
        let cpu_at = |slot: u32, at: u32| D3D12_CPU_DESCRIPTOR_HANDLE { ptr: shared.cpu + ((slot + at) * shared.step) as usize };
        let gpu_at = |slot: u32| D3D12_GPU_DESCRIPTOR_HANDLE { ptr: shared.gpu + u64::from(slot * shared.step) };
        // One table to each picture made, alike but for the picture.
        let first = shared.next.fetch_add(count as u32, Relaxed);
        let mut tables = Vec::with_capacity(count);
        for (k, output) in f.outputs.iter().take(count).enumerate() {
            let slot = first.wrapping_add(k as u32) % TABLES * TABLE;
            let cpu = |at| cpu_at(slot, at);
            srv(&history.picture, f.format, cpu(0));
            srv(f.picture, f.format, cpu(1));
            srv(depth, format_of(depth), cpu(2));
            srv(f.vectors, format_of(f.vectors), cpu(3));
            srv(depth_a, format_of(depth_a), cpu(4));
            srv(vectors_a, format_of(vectors_a), cpu(5));
            uav(&self.dilated, DXGI_FORMAT_R16G16B16A16_FLOAT, cpu(6));
            let keys = D3D12_UNORDERED_ACCESS_VIEW_DESC {
                Format: DXGI_FORMAT_R32_UINT,
                ViewDimension: D3D12_UAV_DIMENSION_BUFFER,
                Anonymous: D3D12_UNORDERED_ACCESS_VIEW_DESC_0 {
                    Buffer: D3D12_BUFFER_UAV { NumElements: u32::try_from(key_buffer_elements(render)).unwrap_or(u32::MAX), ..Default::default() },
                },
            };
            // SAFETY: a live buffer and a slot of our heap.
            unsafe { device.CreateUnorderedAccessView(&self.keys, None::<&ID3D12Resource>, Some(&keys), cpu(7)) };
            for (l, level) in self.levels.iter().enumerate() {
                uav(level, DXGI_FORMAT_R16G16B16A16_FLOAT, cpu(8 + l as u32));
            }
            uav(output, write_format(f.format), cpu(15));
            tables.push(gpu_at(slot));
        }
        let groups = |s: [u32; 2]| (s[0].div_ceil(8), s[1].div_ceil(8));
        let ours = [&history.picture, depth_a, vectors_a];
        // SAFETY: an open list; our heap, root signatures and programs live for the run; the tables are written above; what they name lives
        // until the list has run (ours with the context, which the caller keeps; the caller's own).
        unsafe {
            let dispatch = |pass: usize, table: D3D12_GPU_DESCRIPTOR_HANDLE, c: &Constants, size: [u32; 2]| {
                list.SetPipelineState(&shared.pipelines[pass]);
                list.SetComputeRoot32BitConstants(0, CONSTANTS, (c as *const Constants).cast(), 0);
                list.SetComputeRootDescriptorTable(1, table);
                let (x, y) = groups(size);
                list.Dispatch(x, y, 1);
                written(list);
            };
            list.SetDescriptorHeaps(&[Some(shared.views.clone())]);
            turn(list, &ours, At::Home, At::Read);
            if scale_depth {
                let slot = TABLES * TABLE + first % TABLES * DEPTH_TABLE;
                srv(f.depth, format_of(f.depth), cpu_at(slot, 0));
                uav(depth, DXGI_FORMAT_R32_FLOAT, cpu_at(slot, 1));
                let sizes = [f.render, f.depth_size];
                turn(list, &[depth], At::Home, At::Written);
                list.SetComputeRootSignature(&shared.depth_root);
                list.SetPipelineState(&shared.depth);
                list.SetComputeRoot32BitConstants(0, DEPTH_CONSTANTS, sizes.as_ptr().cast(), 0);
                list.SetComputeRootDescriptorTable(1, gpu_at(slot));
                let (x, y) = groups(f.render);
                list.Dispatch(x, y, 1);
                turn(list, &[depth], At::Written, At::Read);
            }
            list.SetComputeRootSignature(&shared.root);
            if !show_b {
                dispatch(PREP, tables[0], &base, base.rsz);
            }
            for (k, &table) in tables.iter().enumerate() {
                let mut c = base;
                c.t = (k + 1) as f32 / (count + 1) as f32;
                if !show_b {
                    dispatch(CLEAR, table, &c, self.level_size[0]);
                    dispatch(KEYS, table, &c, base.rsz);
                    dispatch(TIE, table, &c, base.rsz);
                    dispatch(SCATTER, table, &c, base.rsz);
                    for l in 0..LEVELS {
                        c.level = l as u32;
                        dispatch(DOWN, table, &c, self.level_size[l + 1]);
                    }
                    for l in (0..LEVELS).rev() {
                        c.level = l as u32;
                        dispatch(UP, table, &c, active_mip_size(base.rsz, l as u32));
                    }
                    c.level = 0;
                }
                dispatch(RESOLVE, table, &c, f.size);
            }
            // This frame becomes the frame before.
            let sources = [f.picture, depth, f.vectors];
            turn(list, &sources, At::Read, At::CopyFrom);
            turn(list, &ours, At::Read, At::CopyTo);
            for (from, to) in sources.iter().zip(ours) {
                list.CopyResource(to, *from);
            }
            turn(list, &ours, At::CopyTo, At::Home);
            turn(list, &[f.picture, f.vectors], At::CopyFrom, At::Read);
            turn(list, &[depth], At::CopyFrom, if scale_depth { At::Home } else { At::Read });
        }
        history.render = f.render;
        history.vectors_scale = f.vectors_scale;
        history.valid = true;
        Ok(replaced)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[test]
    fn the_pyramid_s_levels_cover_the_frame_and_the_keys_two_words_a_texel() {
        assert_eq!(active_mip_size([1280, 720], 0), [1280, 720]);
        assert_eq!(active_mip_size([1280, 720], 1), [640, 360]);
        assert_eq!(active_mip_size([1281, 721], 1), [641, 361]);
        assert_eq!(active_mip_size([1280, 720], LEVELS as u32), [20, 12]);
        assert_eq!(active_mip_size([0, 0], 3), [1, 1]);
        assert_eq!(key_buffer_elements([1280, 720]), 1280 * 720 * 2);
        assert_eq!(key_buffer_elements([0, 5]), 10);
        assert_eq!(CODE.len(), RESOLVE + 2, "every pass but larp's interface, PASS 8 at TIE");
        assert!(CODE.iter().chain([&DEPTH_CODE]).all(|c| c.starts_with(b"DXBC")), "signed DXIL containers");
    }

    #[test]
    fn rules_are_turned_off_by_name() {
        assert_eq!(switches_of(""), 0);
        assert_eq!(switches_of("nogap, noedge"), 8 | 16);
        assert_eq!(switches_of("mvflip,nofringe,unknown"), 256 | 0x8000_0000);
    }

    #[test]
    fn the_frame_before_s_motion_is_scaled_to_the_grid_now() {
        assert_eq!(motion_scale_to_render_grid([1.0, 1.0], [1280, 720], [1920, 1080]), [1.5, 1.5]);
        assert_eq!(motion_scale_to_render_grid([0.5, 2.0], [1280, 720], [2560, 720]), [1.0, 2.0]);
        for scale in [[1.25, 0.5], [0.0, -1.0]] {
            let same = motion_scale_to_render_grid(scale, [1920, 1080], [1920, 1080]);
            assert_eq!(same.map(f32::to_bits), scale.map(f32::to_bits));
        }
        assert!(motion_scale_to_render_grid([1.0, 1.0], [0, 0], [10, 10]).iter().all(|v| v.is_finite()));
        assert_eq!(read_format(DXGI_FORMAT_D32_FLOAT), DXGI_FORMAT_R32_FLOAT);
        assert_eq!(write_format(DXGI_FORMAT_R8G8B8A8_UNORM_SRGB), DXGI_FORMAT_R8G8B8A8_UNORM);
    }

    fn desc(size: [u32; 2], format: DXGI_FORMAT, mips: u16) -> D3D12_RESOURCE_DESC {
        D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
            Width: size[0].into(),
            Height: size[1],
            DepthOrArraySize: 1,
            MipLevels: mips,
            Format: format,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            ..Default::default()
        }
    }

    fn previous(mips: u16) -> History<Arc<D3D12_RESOURCE_DESC>> {
        History {
            picture: Arc::new(desc([1920, 1080], DXGI_FORMAT_R8G8B8A8_UNORM, 1)),
            inputs: Some([Arc::new(desc([1920, 1080], DXGI_FORMAT_R32_FLOAT, mips)), Arc::new(desc([1920, 1080], DXGI_FORMAT_R16G16_FLOAT, 1))]),
            render: [1920, 1080],
            vectors_scale: [1.0; 2],
            valid: true,
        }
    }

    #[test]
    fn copies_of_another_kind_are_made_anew_and_the_old_ones_kept_for_the_list() {
        let sources = [desc([1920, 1080], DXGI_FORMAT_R32_FLOAT, 1), desc([1920, 1080], DXGI_FORMAT_R16G16_FLOAT, 1)];
        // The same kind: kept, and a frame before to make pictures from unless reset.
        let mut same = previous(1);
        let (retired, show_b) = same.prepare_inputs(sources, false, |r| **r, |d, _| Ok(Arc::new(*d))).unwrap();
        assert!(retired.is_none() && !show_b && same.valid);
        assert!(same.prepare_inputs(sources, true, |r| **r, |d, _| Ok(Arc::new(*d))).unwrap().1, "a reset shows the frame now");
        // Another kind (mips): made anew, no frame before, the old ones handed back to be kept with the list.
        let mut other = previous(2);
        let old = other.inputs.as_ref().unwrap().each_ref().map(Arc::downgrade);
        let (retired, show_b) = other.prepare_inputs(sources, false, |r| **r, |d, _| Ok(Arc::new(*d))).unwrap();
        assert!(show_b && !other.valid);
        assert!(old.iter().all(|w| w.upgrade().is_some()));
        drop(retired);
        assert!(old.iter().all(|w| w.upgrade().is_none()));
        // A failed making keeps both old copies.
        let mut failing = previous(2);
        let kept = failing.inputs.clone().unwrap();
        let mut n = 0;
        let result = failing.prepare_inputs(sources, false, |r| **r, |d, _| {
            n += 1;
            if n == 2 { Err("no memory".into()) } else { Ok(Arc::new(*d)) }
        });
        assert!(result.is_err() && failing.valid);
        assert!(failing.inputs.unwrap().iter().zip(&kept).all(|(a, b)| Arc::ptr_eq(a, b)));
    }
}
