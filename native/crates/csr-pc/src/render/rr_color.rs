//! The engine's picture cleaned of NaNs, infinities and negative values before DLSS Ray Reconstruction takes it (`LARP_RR_SANITIZE_COLOR=1`,
//! off by default; NVIDIA, with Ray Reconstruction).
//!
//! One such value in Ray Reconstruction's colour input stays in its history and spreads over the frames after it (black or white blotches that
//! grow). A pass of ours (`shaders/rr_color.hlsl`) copies the picture into a texture of ours of the same kind, each of those values nought and
//! the rest at most 65000; Ray Reconstruction reads that one, Super Resolution the engine's as it is. A picture of a format the pass cannot
//! write goes as it is.
//!
//! After larp-more-better v0.8.1 `crates/larp-gpu/src/dlss/mask_combine.rs` (`LARP_RR_SANITIZE_COLOR`, `sanitize_color_format`; on there by
//! default), GPL-3.0-or-later. Here it is asked for until an NVIDIA run has seen it.
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;

use super::passes::{Is, Pass, texture, turn};
use super::textures::Tex;

/// `LARP_RR_SANITIZE_COLOR=1`. Read once.
pub(super) fn asked() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| super::screen::on("LARP_RR_SANITIZE_COLOR"))
}

/// The format a picture of `format` is read and written in by the pass; none: one it does not write.
pub(super) fn color_view(format: u32) -> Option<DXGI_FORMAT> {
    Some(match format {
        9 | 10 => DXGI_FORMAT_R16G16B16A16_FLOAT,
        26 => DXGI_FORMAT_R11G11B10_FLOAT,
        1 | 2 => DXGI_FORMAT_R32G32B32A32_FLOAT,
        23 | 24 => DXGI_FORMAT_R10G10B10A2_UNORM,
        27 | 28 => DXGI_FORMAT_R8G8B8A8_UNORM,
        11 => DXGI_FORMAT_R16G16B16A16_UNORM,
        _ => return None,
    })
}

const PROGRAM: &[u8] = include_bytes!("../../shaders/rr_color.dxil");

#[derive(Default)]
struct Made {
    pass: Option<Pass>,
    out: Option<([u32; 2], DXGI_FORMAT, ID3D12Resource)>,
    left: Vec<(Instant, ID3D12Resource)>,
}

// SAFETY: D3D12's objects are free-threaded.
unsafe impl Send for Made {}

static MADE: Mutex<Option<Made>> = Mutex::new(None);

fn said_once(why: &str) {
    static SAID: AtomicBool = AtomicBool::new(false);
    if !SAID.swap(true, Relaxed) {
        tracing::info!("Ray Reconstruction: its colour goes uncleaned: {why} (said once)");
    }
}

/// The engine's picture `color` (at home) of `render` cleaned for Ray Reconstruction, in a texture of ours at home before and after; none:
/// it is not asked for, or cannot be (said once).
pub(super) fn for_rays(device: &ID3D12Device, list: &ID3D12GraphicsCommandList7, color: &Arc<Tex>, render: [u32; 2]) -> Option<ID3D12Resource> {
    if !asked() {
        return None;
    }
    let Some(format) = color_view(color.format) else {
        said_once(&format!("the picture is of format {}", color.format));
        return None;
    };
    record(device, list, &color.resource, format, render).inspect_err(|why| said_once(why)).ok()
}

fn record(device: &ID3D12Device, list: &ID3D12GraphicsCommandList7, color: &ID3D12Resource, format: DXGI_FORMAT, render: [u32; 2]) -> Result<ID3D12Resource, String> {
    let mut all = MADE.lock().unwrap_or_else(|e| e.into_inner());
    let all = all.get_or_insert_default();
    all.left.retain(|(since, _)| since.elapsed() < Duration::from_secs(5));
    if all.out.as_ref().is_some_and(|o| (o.0, o.1) != (render, format)) {
        all.left.extend(all.out.take().map(|o| (Instant::now(), o.2)));
    }
    if all.out.is_none() {
        all.out = Some((render, format, texture(device, render, format)?));
    }
    if all.pass.is_none() {
        all.pass = Some(Pass::new(device, PROGRAM, 2, 1, 1)?);
    }
    let (Some(pass), Some((_, _, out))) = (&mut all.pass, &all.out) else { return Err("no texture for it".into()) };
    turn(list, out, Is::Home, Is::Written);
    pass.run(device, list, &render, &[Some((color, format))], &[(out, format)], render.map(|s| s.div_ceil(8)));
    turn(list, out, Is::Written, Is::Home);
    Ok(out.clone())
}

#[cfg(test)]
mod tests {
    use super::super::testgpu::{Gpu, committed};
    use super::*;

    #[test]
    fn the_pictures_kinds_are_written_as_they_are() {
        assert_eq!([color_view(9), color_view(10)], [Some(DXGI_FORMAT_R16G16B16A16_FLOAT); 2]);
        assert_eq!([color_view(26), color_view(2), color_view(24), color_view(28)], [26, 2, 24, 28].map(|f| Some(DXGI_FORMAT(f))));
        // sRGB, integers, one channel.
        for format in [29, 12, 41, 61] {
            assert_eq!(color_view(format), None, "{format}");
        }
    }

    /// The program we embed is signed and is its source's compile.
    #[test]
    fn the_program_is_its_sources_signed_compile() {
        use crate::render::pipelines::tests::{compiled, dxc_is_ours};
        assert!(PROGRAM.starts_with(b"DXBC") && PROGRAM[4..20].iter().any(|&b| b != 0), "compiled with dxil.dll beside dxc.exe");
        let Some(again) = compiled("cs_6_0", include_str!("../../shaders/rr_color.hlsl")) else { return };
        if !dxc_is_ours() {
            return;
        }
        assert!(again == PROGRAM, "shaders/rr_color.dxil is not this source's compile: make it again as its header says");
    }

    #[test]
    fn what_is_no_light_becomes_nought_on_the_card() {
        let Some(gpu) = Gpu::get() else { return };
        const SIZE: [u32; 2] = [16, 8];
        const PITCH: u32 = 256;
        let format = DXGI_FORMAT_R32G32B32A32_FLOAT;
        let (color, d) = (texture(&gpu.device, SIZE, format).unwrap(), &gpu.device);
        let texel = [f32::NAN, f32::INFINITY, -2.0, 1.0e6, 3.5, f32::NAN];
        let mut rows = vec![0u8; (PITCH * SIZE[1]) as usize];
        for (i, v) in texel.iter().enumerate() {
            rows[i * 16..i * 16 + 4].copy_from_slice(&v.to_le_bytes());
            rows[i * 16 + 12..i * 16 + 16].copy_from_slice(&v.to_le_bytes());
        }
        let buffer = committed(d, D3D12_HEAP_TYPE_DEFAULT, rows.len() as u64, D3D12_RESOURCE_FLAG_NONE);
        gpu.write_buffer(&buffer, 0, &rows);
        gpu.copy_rows(&color, &buffer, format, SIZE, PITCH, true);
        let mut out = None;
        gpu.run(|l| out = Some(record(d, l, &color, format, SIZE).unwrap()));
        gpu.copy_rows(&out.unwrap(), &buffer, format, SIZE, PITCH, false);
        let rows = gpu.read_buffer(&buffer, 0, (PITCH * SIZE[1]).into());
        let word = |at: usize| f32::from_le_bytes([rows[at], rows[at + 1], rows[at + 2], rows[at + 3]]);
        assert_eq!((0..6).map(|i| word(i * 16)).collect::<Vec<_>>(), [0.0, 0.0, 0.0, 65000.0, 3.5, 0.0]);
        assert_eq!((0..6).map(|i| word(i * 16 + 12)).collect::<Vec<_>>(), [1.0, 1.0, 0.0, 1.0, 1.0, 1.0], "alpha");
        assert!(gpu.complaints().is_empty(), "{:?}", gpu.complaints());
    }
}
