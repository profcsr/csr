//! How what flat mirrors show moved, for DLSS Ray Reconstruction (its `GBuffer.SpecularMvec`; `LARP_RR_SPECULAR_MOTION=1`, off by default;
//! NVIDIA, with Ray Reconstruction).
//!
//! The engine's movements are those of the surfaces. What a smooth surface mirrors moves otherwise: its point lies as far behind the surface as
//! the ray went, and that point, projected into the frame before with the camera of then, gives how far the mirrored picture moved. The pass
//! (`shaders/rr_motion.hlsl`) does that with the guides ([`super::rr`]: normals, roughness, how far mirrored light went), the picture's depth and
//! movements, the kept water ([`super::rr_water`], whose depth stands for the ground's below) and the engine's transparency mask (glass keeps the
//! engine's movement). Where it does not know, or the surface moves itself, or is rough, a pixel keeps the engine's movement. Without a camera of
//! the frame before (the first picture of Ray Reconstruction, a reset) every pixel does.
//!
//! After vodka v0.9.2 `crates/larp-gpu/src/rr/motion.rs` and `rr/motion.hlsl` (`LARP_RR_SPECULAR_MOTION`), GPL-3.0-or-later. vodka has it on
//! with Ray Reconstruction; here it is asked for, as it has not been seen on a card yet.
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;

use super::passes::{Is, Pass, texture, turn};
use super::rr::{Found, Guides, View};
use super::textures::Tex;
use super::rr_water::Taken;

/// `LARP_RR_SPECULAR_MOTION=1`. Read once.
pub(super) fn asked() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| super::screen::on("LARP_RR_SPECULAR_MOTION"))
}

/// The format a pass reads the engine's movements in; none: not one of two numbers a texel.
pub(super) fn vectors_view(format: u32) -> Option<DXGI_FORMAT> {
    match format {
        15 | 16 => Some(DXGI_FORMAT_R32G32_FLOAT),
        33 | 34 => Some(DXGI_FORMAT_R16G16_FLOAT),
        _ => None,
    }
}

/// From the camera's coordinates now into the one's before: three rows, each taking (x, y, z, 1). The eyes' distance is taken before it is
/// turned, so that small moves stay.
fn relative(now: &View, before: &View) -> [[f32; 4]; 3] {
    let (axes, then) = (now.axes(), before.axes());
    let (eye, was) = (now.eye(), before.eye());
    std::array::from_fn(|i| std::array::from_fn(|j| (0..3).map(|k| then[i][k] * if j == 3 { eye[k] - was[k] } else { axes[j][k] }).sum()))
}

/// What the pass reads.
pub(super) struct Inputs<'a> {
    pub(super) render: [u32; 2],
    pub(super) now: &'a View,
    /// The camera of the picture before, if Ray Reconstruction made it and nothing was reset.
    pub(super) before: Option<&'a View>,
    /// The engine's scale of its movements to pixels.
    pub(super) scale: [f32; 2],
    pub(super) depth: (&'a ID3D12Resource, DXGI_FORMAT),
    pub(super) vectors: (&'a ID3D12Resource, DXGI_FORMAT),
    /// The guides: normals and roughness, how far mirrored light went (if that is known).
    pub(super) normals: &'a ID3D12Resource,
    pub(super) hit: Option<&'a ID3D12Resource>,
    pub(super) water: Option<&'a Taken>,
    pub(super) glass: Option<(&'a ID3D12Resource, DXGI_FORMAT)>,
}

const WORDS: usize = 24;

/// What the program is told of a picture of `render`: whether how far mirrored light went is known (`hit`), the kept water's turn, and the
/// camera before with the scale of the engine's movements, if both are there.
fn words(render: [u32; 2], now: &View, before: Option<&View>, scale: [f32; 2], hit: bool, water: Option<u32>) -> [u32; WORDS] {
    let mut w = [0u32; WORDS];
    w[..2].copy_from_slice(&render);
    w[2] = u32::from(hit) | u32::from(water.is_some()) << 2;
    w[3] = water.unwrap_or(0);
    let lens = |v: &View| [v.projection[0][0], v.projection[1][1]];
    if let Some(before) = before.filter(|_| scale.iter().all(|s| s.is_finite() && *s != 0.0)) {
        w[2] |= 8;
        w[4..6].copy_from_slice(&scale.map(f32::to_bits));
        let p = &now.projection;
        w[6..8].copy_from_slice(&[p[2][2].to_bits(), p[3][2].to_bits()]);
        w[8..10].copy_from_slice(&lens(now).map(f32::to_bits));
        w[10..12].copy_from_slice(&lens(before).map(f32::to_bits));
        for (row, to) in relative(now, before).iter().zip(w[12..].chunks_exact_mut(4)) {
            to.copy_from_slice(&row.map(f32::to_bits));
        }
    }
    w
}

const PROGRAM: &[u8] = include_bytes!("../../shaders/rr_motion.dxil");
const FORMAT: DXGI_FORMAT = DXGI_FORMAT_R16G16_FLOAT;
const GUIDE: DXGI_FORMAT = DXGI_FORMAT_R16G16B16A16_FLOAT;
const HIT: DXGI_FORMAT = DXGI_FORMAT_R16_FLOAT;

#[derive(Default)]
struct Made {
    pass: Option<Pass>,
    out: Option<([u32; 2], ID3D12Resource)>,
    left: Vec<(Instant, ID3D12Resource)>,
}

// SAFETY: D3D12's objects are free-threaded.
unsafe impl Send for Made {}

static MADE: Mutex<Option<Made>> = Mutex::new(None);

/// Records the movements of what is mirrored; what is read is at home, as they are before and after.
pub(super) fn record(device: &ID3D12Device, list: &ID3D12GraphicsCommandList7, i: &Inputs) -> Result<ID3D12Resource, String> {
    let mut all = MADE.lock().unwrap_or_else(|e| e.into_inner());
    let all = all.get_or_insert_default();
    all.left.retain(|(since, _)| since.elapsed() < Duration::from_secs(5));
    if all.out.as_ref().is_some_and(|o| o.0 != i.render) {
        all.left.extend(all.out.take().map(|o| (Instant::now(), o.1)));
    }
    if all.out.is_none() {
        all.out = Some((i.render, texture(device, i.render, FORMAT)?));
    }
    if all.pass.is_none() {
        all.pass = Some(Pass::new(device, PROGRAM, WORDS as u32, 7, 1)?);
    }
    let (Some(pass), Some((_, out))) = (&mut all.pass, &all.out) else { return Err("no movements".into()) };
    let water = i.water.map(Taken::reads);
    let reads = [Some((i.normals, GUIDE)), Some(i.depth), Some(i.vectors), i.hit.map(|h| (h, HIT)), water.map(|w| w[0]), water.map(|w| w[1]), i.glass];
    turn(list, out, Is::Home, Is::Written);
    let words = words(i.render, i.now, i.before, i.scale, i.hit.is_some(), i.water.map(|w| w.turn));
    pass.run(device, list, &words, &reads, &[(out, FORMAT)], i.render.map(|s| s.div_ceil(8)));
    turn(list, out, Is::Written, Is::Home);
    Ok(out.clone())
}

/// The movements of what is mirrored for a picture Ray Reconstruction makes of what was `found`, its `guides`, the camera `before`, the kept
/// `water`, the picture's depth and movements, the engine's `masks`, the scale of its movements and the picture's size; none: the library goes
/// without (said once).
#[allow(clippy::too_many_arguments)]
pub(super) fn for_rays(
    device: &ID3D12Device,
    list: &ID3D12GraphicsCommandList7,
    found: &Found,
    guides: &Guides,
    before: Option<&View>,
    water: Option<&Taken>,
    [depth, vectors]: [&Arc<Tex>; 2],
    masks: &[Option<Arc<Tex>>; 2],
    scale: [f32; 2],
    render: [u32; 2],
) -> Option<ID3D12Resource> {
    let Some(depth_view) = depth.view_format(0, false, 0) else {
        said_once("the picture's depth cannot be read");
        return None;
    };
    let Some(vectors_view) = vectors_view(vectors.format) else {
        said_once(&format!("the engine's movements are of format {}", vectors.format));
        return None;
    };
    let glass = masks[1].as_ref().and_then(|t| super::rr_glass::view_of(t, render).map(|f| (&t.resource, f)));
    let inputs = Inputs {
        render,
        now: &found.view,
        before,
        scale,
        depth: (&depth.resource, DXGI_FORMAT(depth_view as i32)),
        vectors: (&vectors.resource, vectors_view),
        normals: &guides[2],
        hit: found.mirrored().then_some(&guides[3]),
        water,
        glass,
    };
    record(device, list, &inputs).inspect_err(|why| said_once(why)).ok()
}

fn said_once(why: &str) {
    static SAID: AtomicBool = AtomicBool::new(false);
    if !SAID.swap(true, Relaxed) {
        tracing::info!("Ray Reconstruction: no movements of what mirrors show: {why} (said once)");
    }
}

#[cfg(test)]
#[path = "rr_motion_tests.rs"]
mod tests;
