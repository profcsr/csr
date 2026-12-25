//! FSR Ray Regeneration's two programs of ours around AMD's denoiser ([`super::rayregen`], `shaders/rayregen.hlsl`). The prepass turns what
//! the engine hands FSR (its noisy picture, depth, movement, reactive mask and exposure) and Ray Reconstruction's guides ([`super::rr`]:
//! diffuse albedo, the specular albedo the environment gives, world normal with roughness, how far mirrored light went) into what the
//! denoiser takes (`ffx_denoiser.h`):
//!
//! - linear depth (R32F): the distance along the camera's axis, 0 for the sky (outside the dispatch's `linearDepthBounds`: passed through);
//! - motion (RGBA16F): RG the engine's vectors as `PreviousUV - CurrentUV` (FSR's convention, scaled by FSR's `motionVectorScale` over the
//!   render or output size), B the linear depth delta `PreviousLinearDepth - CurrentLinearDepth` of the point reprojected as still geometry
//!   with the previous camera (0 where the engine's vector disagrees: something that moves);
//! - normals (RGBA16F): RG octahedral in `[0, 1]` (AMD's `NormalToOctahedronUv`), B linear roughness, A material type 0;
//! - the indirect diffuse and indirect specular signals (RGBA16F): the picture split between the two and divided by its albedo, A the hit
//!   distance;
//! - what goes around the denoiser (RGBA16F): the engine's transparencies by its reactive mask, negative colour, what does not survive the
//!   half-float round trip; A 1 for a texel kept whole (sky, no albedo, no normal).
//!
//! The compose pass multiplies the denoised signals back by the same albedos, undoes the exposure normalisation and adds what went around:
//! a texel the denoiser leaves as it was comes back as the engine's colour ([`mirror`] and the tests check the arithmetic).
//!
//! Exposure: the signals are in FSR's own input units, `colour / preExposure * exposure`, so the denoiser's history keeps no old brightness
//! when the engine's eye adaptation moves, and AMD's maximum radiance means the same in every scene.
//!
//! From larp picks110 9c0acbbe0a (`rayregen/pass.rs`, ours, GPL-3.0-or-later), written anew for csr's passes: linear depth from the camera's
//! projection as the guides take it, Ray Reconstruction's guides as they are. The split and its constants are adapted from
//! Rselless/ray-regen-bridge (GPL-3.0: `fsrd_prepass.hlsl`, `fsrd_compose.hlsl`, `fsrd_common.hlsli`: split modes, minimum albedo 0.02,
//! minimum total 0.004, the still-reprojection depth delta) and 7ROBE/OptiScaler `FSRDInputConv.hlsl` (GPL-3.0: the residual carried around
//! the denoiser); the octahedral encoding is AMD's (FSR SDK manual, Denoising; MIT). See NOTICE.md.
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;

use super::passes::{Is, Pass, Seen, texture, turn};

const PREPASS: &[u8] = include_bytes!("../../shaders/rayregen_prepass.dxil");
const COMPOSE: &[u8] = include_bytes!("../../shaders/rayregen_compose.dxil");

/// The constants of both programs ([`constants`]).
pub(super) const WORDS: usize = 44;
/// What the prepass reads and writes, and the compose pass.
const PREPASS_IO: (u32, u32) = (9, 6);
const COMPOSE_IO: (u32, u32) = (7, 1);

/// Flags the programs test.
pub(super) const HAS_PREVIOUS: u32 = 1;
pub(super) const HAS_EXPOSURE: u32 = 2;
pub(super) const HAS_REACTIVE: u32 = 4;

/// The albedo floors and the luminance weights (`fsrd_common.hlsli`), as the programs have them (for [`mirror`]; the tests check the two).
#[cfg(test)]
pub(super) const MIN_ALBEDO: f32 = 0.02;
#[cfg(test)]
pub(super) const MIN_TOTAL_ALBEDO: f32 = 0.004;
#[cfg(test)]
pub(super) const LUMA: [f32; 3] = [0.2126, 0.7152, 0.0722];
/// Below half-float's largest: what a signal channel is clamped to.
#[cfg(test)]
pub(super) const MAX_HALF: f32 = 65000.0;
/// The specular hit distance where the guides found none (larp's steady 64 m without a snapshot).
pub(super) const SPECULAR_HIT: f32 = 64.0;

/// How the picture is split between the diffuse and specular signals (`LARP_FSR_RAY_REGEN_SPLIT`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Split {
    /// By the albedos' luminance.
    Albedo = 0,
    /// All specular (roughness-aware), divided by the total albedo.
    Specular = 1,
    /// Smooth surfaces all specular (sharp reflections), rough ones by albedo (the default).
    Roughness = 2,
}

impl Split {
    pub(super) fn parse(value: Option<&str>) -> Split {
        match value.map(|v| v.trim().to_ascii_lowercase()).as_deref() {
            Some("albedo" | "0") => Split::Albedo,
            Some("specular" | "1") => Split::Specular,
            _ => Split::Roughness,
        }
    }
}

/// A camera as the prepass takes it: its axes in the world (`forward` the way it looks) and its projection's scales.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Basis {
    pub(super) right: [f32; 3],
    pub(super) up: [f32; 3],
    pub(super) forward: [f32; 3],
    pub(super) projection: [f32; 2],
}

/// What the constants carry.
#[derive(Clone, Copy, Debug)]
pub(super) struct Params {
    pub(super) size: [u32; 2],
    pub(super) flags: u32,
    pub(super) split: Split,
    /// Linear depth is `depth_scale / (depth + depth_bias)` (the projection's `[3][2]` and `[2][2]`).
    pub(super) depth: [f32; 2],
    pub(super) pre_exposure: f32,
    pub(super) diffuse_hit: f32,
    pub(super) mv_scale: [f32; 2],
    pub(super) mv_texel: [f32; 2],
    pub(super) bypass_gain: f32,
    pub(super) static_mv_error: f32,
    /// At or beyond it a texel is the sky.
    pub(super) far_bound: f32,
    pub(super) camera: Basis,
    pub(super) previous: Basis,
    /// `PreviousPosition - CurrentPosition`, in the world.
    pub(super) position_delta: [f32; 3],
}

/// The words of both programs, as `Constants` in `shaders/rayregen.hlsl` lays them out.
pub(super) fn constants(p: &Params) -> [u32; WORDS] {
    let mut w = [0u32; WORDS];
    let f = f32::to_bits;
    w[..4].copy_from_slice(&[p.size[0], p.size[1], p.flags, p.split as u32]);
    w[4..8].copy_from_slice(&[f(p.depth[0]), f(p.depth[1]), f(p.pre_exposure), f(p.diffuse_hit)]);
    w[8..12].copy_from_slice(&[f(p.mv_scale[0]), f(p.mv_scale[1]), f(p.mv_texel[0]), f(p.mv_texel[1])]);
    w[12..16].copy_from_slice(&[f(p.bypass_gain), f(p.static_mv_error), f(p.far_bound), f(SPECULAR_HIT)]);
    let axis = |w: &mut [u32], v: [f32; 3], last: f32| w.copy_from_slice(&[f(v[0]), f(v[1]), f(v[2]), f(last)]);
    let (c, q) = (&p.camera, &p.previous);
    axis(&mut w[16..20], c.right, c.projection[0]);
    axis(&mut w[20..24], c.up, c.projection[1]);
    axis(&mut w[24..28], c.forward, 0.0);
    axis(&mut w[28..32], q.right, q.projection[0]);
    axis(&mut w[32..36], q.up, q.projection[1]);
    axis(&mut w[36..40], q.forward, 0.0);
    axis(&mut w[40..44], p.position_delta, 0.0);
    w
}

/// The two programs, made at the first frame that needs them.
pub(super) struct Programs {
    prepass: Pass,
    compose: Pass,
}

impl Programs {
    pub(super) fn new(device: &ID3D12Device) -> Result<Programs, String> {
        Ok(Programs {
            prepass: Pass::new(device, PREPASS, WORDS as u32, PREPASS_IO.0, PREPASS_IO.1)?,
            compose: Pass::new(device, COMPOSE, WORDS as u32, COMPOSE_IO.0, COMPOSE_IO.1)?,
        })
    }
}

const HALF: DXGI_FORMAT = DXGI_FORMAT_R16G16B16A16_FLOAT;

/// Our textures at a render size, at home between frames.
pub(super) struct Textures {
    pub(super) size: [u32; 2],
    pub(super) linear_depth: ID3D12Resource,
    pub(super) motion: ID3D12Resource,
    pub(super) normals: ID3D12Resource,
    pub(super) diffuse_in: ID3D12Resource,
    pub(super) specular_in: ID3D12Resource,
    pub(super) bypass: ID3D12Resource,
    pub(super) diffuse_out: ID3D12Resource,
    pub(super) specular_out: ID3D12Resource,
    /// The picture FSR takes in the place of the engine's.
    pub(super) composed: ID3D12Resource,
}

// SAFETY: D3D12's objects are free-threaded.
unsafe impl Send for Textures {}

impl Textures {
    pub(super) fn new(device: &ID3D12Device, size: [u32; 2]) -> Result<Textures, String> {
        let half = || texture(device, size, HALF);
        Ok(Textures {
            size,
            linear_depth: texture(device, size, DXGI_FORMAT_R32_FLOAT)?,
            motion: half()?,
            normals: half()?,
            diffuse_in: half()?,
            specular_in: half()?,
            bypass: half()?,
            diffuse_out: half()?,
            specular_out: half()?,
            composed: half()?,
        })
    }

    /// What the prepass writes, in the order of its `u` registers.
    fn prepared(&self) -> [&ID3D12Resource; 6] {
        [&self.linear_depth, &self.motion, &self.normals, &self.diffuse_in, &self.specular_in, &self.bypass]
    }
}

/// What the prepass reads of the engine's, each at [`Is::Read`] (FSR's own state for them) and in the format it is seen in.
pub(super) struct Engine<'a> {
    pub(super) colour: Seen<'a>,
    pub(super) depth: Seen<'a>,
    pub(super) vectors: Seen<'a>,
    pub(super) reactive: Option<Seen<'a>>,
    pub(super) exposure: Option<Seen<'a>>,
}

/// Ray Reconstruction's guides ([`super::rr::guides`]): colour, what is mirrored head on, normal and roughness, how far; at home.
pub(super) type Guides = super::rr::Guides;

/// The guides' formats ([`super::rr`]'s `FORMATS`).
const GUIDE_FORMATS: [DXGI_FORMAT; 4] = [HALF, HALF, HALF, DXGI_FORMAT_R16_FLOAT];

/// Records the prepass. Our textures are at home before and after.
pub(super) fn prepass(device: &ID3D12Device, list: &ID3D12GraphicsCommandList7, programs: &mut Programs, engine: &Engine, guides: &Guides, ours: &Textures, words: &[u32; WORDS]) {
    let guide = |i: usize| Some((&guides[i], GUIDE_FORMATS[i]));
    let reads = [Some(engine.colour), Some(engine.depth), Some(engine.vectors), engine.reactive, engine.exposure, guide(0), guide(1), guide(2), guide(3)];
    let outs = ours.prepared();
    let formats = [DXGI_FORMAT_R32_FLOAT, HALF, HALF, HALF, HALF, HALF];
    let writes: Vec<Seen> = outs.iter().zip(formats).map(|(t, f)| (*t, f)).collect();
    outs.iter().for_each(|t| turn(list, t, Is::Home, Is::Written));
    programs.prepass.run(device, list, words, &reads, &writes, groups(ours.size));
    outs.iter().for_each(|t| turn(list, t, Is::Written, Is::Home));
}

/// Records the compose pass, after the denoiser wrote its outputs. The composed picture is left at [`Is::Read`], for FSR.
pub(super) fn compose(device: &ID3D12Device, list: &ID3D12GraphicsCommandList7, programs: &mut Programs, engine: &Engine, guides: &Guides, ours: &Textures, words: &[u32; WORDS]) {
    let reads = [
        Some((&ours.diffuse_out, HALF)),
        Some((&ours.specular_out, HALF)),
        Some((&ours.bypass, HALF)),
        Some(engine.colour),
        engine.exposure,
        Some((&guides[0], GUIDE_FORMATS[0])),
        Some((&guides[1], GUIDE_FORMATS[1])),
    ];
    turn(list, &ours.composed, Is::Home, Is::Written);
    programs.compose.run(device, list, words, &reads, &[(&ours.composed, HALF)], groups(ours.size));
    turn(list, &ours.composed, Is::Written, Is::Read);
}

fn groups(size: [u32; 2]) -> [u32; 2] {
    size.map(|s| s.div_ceil(8))
}

/// A barrier on every unordered access recorded before it: AMD's denoiser recorded its own, and OpenNR-OptiScaler (GPL-3.0, its pipeline
/// contract) saw AMD's runtime hang where an upscaler followed its dispatch on one list without one.
pub(super) fn after_denoiser(list: &ID3D12GraphicsCommandList7) {
    let barrier = D3D12_RESOURCE_BARRIER {
        Type: D3D12_RESOURCE_BARRIER_TYPE_UAV,
        Flags: D3D12_RESOURCE_BARRIER_FLAG_NONE,
        Anonymous: D3D12_RESOURCE_BARRIER_0 { UAV: std::mem::ManuallyDrop::new(D3D12_RESOURCE_UAV_BARRIER { pResource: std::mem::ManuallyDrop::new(None) }) },
    };
    // SAFETY: an open list of ours; a barrier on all resources, which names none.
    unsafe { list.ResourceBarrier(&[barrier]) };
}

/// The arithmetic of the programs in Rust, for the tests: keep it alike to `shaders/rayregen.hlsl`.
#[cfg(test)]
pub(super) mod mirror {
    use super::*;

    fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
        a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
    }

    /// The program's fold sign: +1 for 0.
    fn sign(v: f32) -> f32 {
        if v >= 0.0 { 1.0 } else { -1.0 }
    }

    pub(in super::super) fn oct_encode(n: [f32; 3]) -> [f32; 2] {
        let l1 = n[0].abs() + n[1].abs() + n[2].abs();
        let (mut x, mut y) = (n[0] / l1, n[1] / l1);
        let k = [sign(x), sign(y)];
        if n[2] < 0.0 {
            (x, y) = ((1.0 - y.abs()) * k[0], (1.0 - x.abs()) * k[1]);
        }
        [x * 0.5 + 0.5, y * 0.5 + 0.5]
    }

    /// AMD's decoder (FSR SDK manual, Denoising): what the encoding must invert.
    pub(in super::super) fn oct_decode(uv: [f32; 2]) -> [f32; 3] {
        let (u, v) = (uv[0] * 2.0 - 1.0, uv[1] * 2.0 - 1.0);
        let (mut x, mut y, z) = (u, v, 1.0 - u.abs() - v.abs());
        let t = (-z).clamp(0.0, 1.0);
        x += if x >= 0.0 { -t } else { t };
        y += if y >= 0.0 { -t } else { t };
        let l = (x * x + y * y + z * z).sqrt();
        [x / l, y / l, z / l]
    }

    pub(in super::super) fn modulation(split: Split, diffuse: [f32; 3], specular: [f32; 3]) -> Option<([f32; 3], [f32; 3], f32)> {
        let dmod = diffuse.map(|v| v.max(MIN_ALBEDO));
        let smod = match split {
            Split::Albedo => specular.map(|v| v.max(MIN_ALBEDO)),
            _ => std::array::from_fn(|i| (diffuse[i] + specular[i]).max(MIN_ALBEDO)),
        };
        let (ld, ls) = (dot(diffuse, LUMA), dot(specular, LUMA));
        if !(ld + ls >= MIN_TOTAL_ALBEDO) {
            return None;
        }
        Some((dmod, smod, (ld / (ld + ls)).clamp(0.0, 1.0)))
    }

    fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
        let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    }

    pub(in super::super) fn diffuse_weight(split: Split, ratio: f32, roughness: f32) -> f32 {
        match split {
            Split::Specular => 0.0,
            Split::Roughness => ratio * smoothstep(0.15, 0.6, roughness),
            Split::Albedo => ratio,
        }
    }

    /// The prepass's signals of one usable texel: (diffuse, specular, around).
    pub(in super::super) fn split(
        split_mode: Split,
        colour: [f32; 3],
        diffuse: [f32; 3],
        specular: [f32; 3],
        roughness: f32,
        beta: f32,
        scale: f32,
    ) -> Option<([f32; 3], [f32; 3], [f32; 3])> {
        let (dmod, smod, ratio) = modulation(split_mode, diffuse, specular)?;
        let handed = colour.map(|c| c.max(0.0) * (1.0 - beta));
        let wd = diffuse_weight(split_mode, ratio, roughness);
        let ld: [f32; 3] = std::array::from_fn(|i| (handed[i] * scale * wd / dmod[i]).min(MAX_HALF));
        let ls: [f32; 3] = std::array::from_fn(|i| (handed[i] * scale * (1.0 - wd) / smod[i]).min(MAX_HALF));
        let residual: [f32; 3] = std::array::from_fn(|i| (handed[i] * scale - (ld[i] * dmod[i] + ls[i] * smod[i])).max(0.0));
        let around = std::array::from_fn(|i| colour[i] - handed[i] + residual[i] / scale);
        Some((ld, ls, around))
    }

    /// The compose pass of one denoised texel.
    pub(in super::super) fn compose_texel(split_mode: Split, d: [f32; 3], s: [f32; 3], around: [f32; 3], diffuse: [f32; 3], specular: [f32; 3], scale: f32) -> [f32; 3] {
        let (dmod, smod, _) = modulation(split_mode, diffuse, specular).expect("a usable texel");
        std::array::from_fn(|i| (d[i].max(0.0) * dmod[i] + s[i].max(0.0) * smod[i]) / scale + around[i])
    }

    /// The prepass's still depth delta, and where the point was seen before.
    pub(in super::super) fn depth_delta(uv: [f32; 2], z: f32, camera: &Basis, previous: &Basis, position_delta: [f32; 3]) -> Option<(f32, [f32; 2])> {
        let ndc = [uv[0] * 2.0 - 1.0, 1.0 - uv[1] * 2.0];
        let (a, b) = (ndc[0] / camera.projection[0] * z, ndc[1] / camera.projection[1] * z);
        let offset: [f32; 3] = std::array::from_fn(|i| a * camera.right[i] + b * camera.up[i] + z * camera.forward[i]);
        let seen: [f32; 3] = std::array::from_fn(|i| offset[i] - position_delta[i]);
        let pz = dot(seen, previous.forward);
        if pz <= 1e-4 {
            return None;
        }
        let p = [dot(seen, previous.right) * previous.projection[0] / pz, dot(seen, previous.up) * previous.projection[1] / pz];
        Some((pz - z, [p[0] * 0.5 + 0.5, 0.5 - p[1] * 0.5]))
    }

    /// The prepass's linear depth of a depth texel.
    pub(in super::super) fn linear(depth: f32, [scale, bias]: [f32; 2]) -> f32 {
        scale / (depth + bias)
    }
}
