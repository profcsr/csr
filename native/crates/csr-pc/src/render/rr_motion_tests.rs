//! The camera before as the pass takes it, its words, and the program: its compile, and on the card what it makes where it does not know.
use super::super::testgpu::{Gpu, committed};
use super::*;

/// The projection of a camera of 90 degrees both ways, depth as the engine's (the larger the nearer).
const PROJECTION: [[f32; 4]; 4] = [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 0.0, -1.0], [0.0, 0.0, 0.1, 0.0]];

/// A camera at `x` on the world's x axis, turned by `yaw` about its y axis.
fn eye(x: f32, yaw: f32) -> View {
    let (s, c) = yaw.sin_cos();
    View::looking([[c, 0.0, -s], [0.0, 1.0, 0.0], [s, 0.0, c]], [x, 0.0, 0.0], PROJECTION)
}

/// How far the middle pixel of a picture 200 wide moves: a mirror 2 ahead, what it shows `travel` behind it (65504: the sky).
fn shift(now: View, before: View, travel: f32) -> f32 {
    let p = if travel == 65504.0 { [0.0, 0.0, -1.0, 0.0] } else { [0.0, 0.0, -2.0 - travel, 1.0] };
    let [x, _, z] = relative(&now, &before).map(|row| row.iter().zip(p).map(|(a, b)| a * b).sum::<f32>());
    100.0 * x / -z
}

#[test]
fn a_flat_mirror_and_a_move_sideways() {
    let fixed = eye(0.0, 0.0);
    assert_eq!(shift(fixed, fixed, 3.0), 0.0);
    assert_eq!(shift(eye(1.0, 0.0), fixed, 3.0), 20.0);
    assert_eq!(shift(eye(1.0, 0.0), fixed, 0.0), 50.0);
}

#[test]
fn a_turn_is_alike_at_any_distance_and_the_sky_does_not_move_with_the_camera() {
    let old = eye(0.0, 0.0);
    let turned = eye(0.0, std::f32::consts::FRAC_PI_4);
    for d in [0.0, 10.0, 65504.0] {
        assert!((shift(turned, old, d) + 100.0).abs() < 0.001, "{d}");
    }
    assert_eq!(shift(eye(1.0, 0.0), old, 65504.0), 0.0);
}

#[test]
fn the_camera_before_is_told_only_with_a_scale_of_the_movements() {
    let (now, before) = (eye(1.0, 0.0), eye(0.0, 0.0));
    let w = words([64, 32], &now, Some(&before), [2.0, -3.0], true, None);
    assert_eq!((w[0], w[1], w[2], w[3]), (64, 32, 1 | 8, 0));
    assert_eq!([f32::from_bits(w[4]), f32::from_bits(w[5])], [2.0, -3.0]);
    assert_eq!([f32::from_bits(w[6]), f32::from_bits(w[7])], [0.0, 0.1], "the depth's two numbers");
    assert_eq!([f32::from_bits(w[8]), f32::from_bits(w[9]), f32::from_bits(w[10]), f32::from_bits(w[11])], [1.0; 4]);
    // The first row: the camera before's right axis, with the eyes' distance in w.
    assert_eq!(w[12..16].iter().map(|&b| f32::from_bits(b)).collect::<Vec<_>>(), [1.0, 0.0, 0.0, 1.0]);
    assert_eq!(words([64, 32], &now, None, [1.0; 2], false, Some(2))[2..4], [4, 2], "the water and its turn");
    for (before, scale) in [(None, [1.0, 1.0]), (Some(&before), [0.0, 1.0]), (Some(&before), [f32::NAN, 1.0])] {
        let w = words([64, 32], &now, before, scale, true, None);
        assert_eq!(w[2], 1, "{scale:?}");
        assert!(w[4..].iter().all(|&b| b == 0));
    }
}

#[test]
fn the_movements_are_read_as_two_numbers_a_texel() {
    assert_eq!([vectors_view(15), vectors_view(16), vectors_view(33), vectors_view(34)].map(|v| v.is_some()), [true; 4]);
    assert_eq!((vectors_view(34), vectors_view(16)), (Some(DXGI_FORMAT_R16G16_FLOAT), Some(DXGI_FORMAT_R32G32_FLOAT)));
    assert_eq!([vectors_view(35), vectors_view(10), vectors_view(41)], [None; 3]);
}

/// The program we embed is signed and is its source's compile.
#[test]
fn the_program_is_its_sources_signed_compile() {
    use crate::render::pipelines::tests::{compiled, dxc_is_ours};
    assert!(PROGRAM.starts_with(b"DXBC") && PROGRAM[4..20].iter().any(|&b| b != 0), "compiled with dxil.dll beside dxc.exe");
    let Some(again) = compiled("cs_6_0", include_str!("../../shaders/rr_motion.hlsl")) else { return };
    if !dxc_is_ours() {
        return;
    }
    assert!(again == PROGRAM, "shaders/rr_motion.dxil is not this source's compile: make it again as its header says");
}

const SIZE: [u32; 2] = [32, 16];
const PITCH: u32 = 256;

fn fill(gpu: &Gpu, t: &ID3D12Resource, format: DXGI_FORMAT, bytes: usize, texel: impl Fn(u32, u32) -> u64) {
    let mut rows = vec![0u8; (PITCH * SIZE[1]) as usize];
    for y in 0..SIZE[1] {
        for x in 0..SIZE[0] {
            let at = (y * PITCH) as usize + x as usize * bytes;
            rows[at..at + bytes].copy_from_slice(&texel(x, y).to_le_bytes()[..bytes]);
        }
    }
    let buffer = committed(&gpu.device, D3D12_HEAP_TYPE_DEFAULT, rows.len() as u64, D3D12_RESOURCE_FLAG_NONE);
    gpu.write_buffer(&buffer, 0, &rows);
    gpu.copy_rows(t, &buffer, format, SIZE, PITCH, true);
}

#[test]
fn without_the_camera_before_or_on_a_rough_surface_the_engines_movement_stays() {
    let Some(gpu) = Gpu::get() else { return };
    let d = &gpu.device;
    let make = |f| texture(d, SIZE, f).unwrap();
    let (normals, depth, vectors, hit) = (make(GUIDE), make(DXGI_FORMAT_R32_FLOAT), make(DXGI_FORMAT_R32G32_FLOAT), make(HIT));
    // Facing the camera; smooth on the left, rough on the right; every ray went 3 (0x4200 in half).
    fill(&gpu, &normals, GUIDE, 8, |x, _| 0x3c00 << 32 | if x < 16 { 0x2c00 << 48 } else { 0x3c00 << 48 });
    fill(&gpu, &depth, DXGI_FORMAT_R32_FLOAT, 4, |_, _| u64::from(0.05f32.to_bits()));
    fill(&gpu, &vectors, DXGI_FORMAT_R32G32_FLOAT, 8, |x, y| u64::from(1.5f32.to_bits()) | u64::from((x as f32 - y as f32).to_bits()) << 32);
    fill(&gpu, &hit, HIT, 2, |_, _| 0x4200);
    let (now, old) = (eye(0.0, 0.0), eye(0.0, 0.0));
    let run = |before: Option<&View>| {
        let mut out = None;
        gpu.run(|l| {
            let i = Inputs {
                render: SIZE,
                now: &now,
                before,
                scale: [1.0, 1.0],
                depth: (&depth, DXGI_FORMAT_R32_FLOAT),
                vectors: (&vectors, DXGI_FORMAT_R32G32_FLOAT),
                normals: &normals,
                hit: Some(&hit),
                water: None,
                glass: None,
            };
            out = Some(record(d, l, &i).unwrap());
        });
        let out = out.unwrap();
        let buffer = committed(d, D3D12_HEAP_TYPE_DEFAULT, (PITCH * SIZE[1]).into(), D3D12_RESOURCE_FLAG_NONE);
        gpu.copy_rows(&out, &buffer, FORMAT, SIZE, PITCH, false);
        let rows = gpu.read_buffer(&buffer, 0, (PITCH * SIZE[1]).into());
        move |x: u32, y: u32| -> [u16; 2] {
            let at = (y * PITCH + x * 4) as usize;
            [u16::from_le_bytes([rows[at], rows[at + 1]]), u16::from_le_bytes([rows[at + 2], rows[at + 3]])]
        }
    };
    let engine = |x: u32, y: u32| [0x3e00u16, half_of(x as f32 - y as f32)];
    let without = run(None);
    for (x, y) in [(3, 2), (20, 9)] {
        assert_eq!(without(x, y), engine(x, y), "{x}, {y}");
    }
    let with = run(Some(&old));
    assert_eq!(with(20, 9), engine(20, 9), "a rough surface");
    assert!(gpu.complaints().is_empty(), "{:?}", gpu.complaints());
}

/// The half of a small whole number.
fn half_of(v: f32) -> u16 {
    if v == 0.0 {
        return 0;
    }
    let (sign, a) = (if v < 0.0 { 0x8000 } else { 0 }, v.abs());
    let e = a.log2().floor() as i32;
    let m = ((a / 2f32.powi(e) - 1.0) * 1024.0).round() as u16;
    sign | ((e + 15) as u16) << 10 | m
}
