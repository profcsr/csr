//! Which water is kept and taken, in which shapes, and the two programs: their compile, and on the card what they make of water.
use super::super::testgpu::{Gpu, committed};
use super::*;

const VIEW: [u32; 2] = [1712, 960];

/// A prepass in frame `now` whose water is recorded.
fn prepass(turns: &mut Turns, now: u64) -> Option<u32> {
    let turn = turns.wanted(VIEW, now).then(|| turns.next(now)).flatten()?;
    turns.left = Some((turn, now));
    Some(turn)
}

#[test]
fn each_picture_takes_the_water_of_its_own_frame_once() {
    let mut turns = Turns::default();
    // Nothing is kept before Ray Reconstruction had a view, nor of another size.
    assert_eq!(prepass(&mut turns, 1), None);
    assert_eq!(turns.take(VIEW, 1), None);
    assert!(turns.wanted(VIEW, 2) && !turns.wanted([856, 480], 2) && !turns.wanted(VIEW, 2 + FRESH));
    let mut last = 0;
    for now in 2..12 {
        let turn = prepass(&mut turns, now).unwrap();
        assert_ne!(turn, last);
        last = turn;
        // (The window may have shown a picture in between.)
        assert_eq!(turns.take(VIEW, now + now % 2), Some((turn, now)));
        assert_eq!(turns.take(VIEW, now + 1), None, "taken once, and none of a frame without water");
    }
}

#[test]
fn water_of_a_skipped_frame_or_of_two_views_is_dropped() {
    let mut turns = Turns::default();
    turns.take(VIEW, 1);
    prepass(&mut turns, 2).unwrap();
    // Its picture took it and failed: the next, of a frame without water, has none.
    assert!(turns.take(VIEW, 2).is_some());
    assert_eq!(turns.take(VIEW, 3), None);
    // A newer one takes its place.
    prepass(&mut turns, 4).unwrap();
    let newer = prepass(&mut turns, 5).unwrap();
    assert_eq!(turns.take(VIEW, 5), Some((newer, 5)));
    // Which of two is the view's? Neither is shown, nor a third.
    prepass(&mut turns, 6).unwrap();
    assert_eq!((prepass(&mut turns, 6), prepass(&mut turns, 6)), (None, None));
    assert_eq!(turns.take(VIEW, 6), None);
    // Another size of view takes none of this one's, and then this one's is not wanted.
    prepass(&mut turns, 7).unwrap();
    assert_eq!(turns.take([856, 480], 7), None);
    assert_eq!(prepass(&mut turns, 8), None);
    turns.take(VIEW, 8);
    assert!(prepass(&mut turns, 9).is_some());
}

#[test]
fn the_prepass_is_read_only_in_shapes_the_passes_know() {
    let r32 = DXGI_FORMAT_R32_FLOAT;
    // As the engine makes them: a typeless or plain surface, depth of one number a texel (with a stencil beside it, its depth plane).
    assert_eq!(readable((28, VIEW), (39, VIEW, Some(41))), Some([SURFACE, r32]));
    assert_eq!(readable((27, VIEW), (19, VIEW, Some(21))), Some([SURFACE, DXGI_FORMAT_R32_FLOAT_X8X24_TYPELESS]));
    assert_eq!(readable((28, VIEW), (41, VIEW, None)), Some([SURFACE, r32]));
    // Another size of either, a surface that is no packed colour, depth of another kind.
    assert_eq!(readable((28, VIEW), (39, [856, 480], Some(41))), None);
    assert_eq!(readable((10, VIEW), (39, VIEW, Some(41))), None);
    assert_eq!(readable((28, VIEW), (54, VIEW, None)), None);
    assert_eq!(readable((28, VIEW), (44, VIEW, Some(46))), None);
    // vodka's words of the table, in entries.
    assert_eq!((SURFACE_AT, DEPTH_AT), ((1, 9), (1, 3)));
}

#[test]
fn the_water_has_the_guides_camera_and_its_turn() {
    let guides: Vec<u32> = (100..118).collect();
    let words = lay_words(&guides, 3);
    assert_eq!(words[..15], guides[..15]);
    assert_eq!(words[15], 3);
}

/// The programs we embed are signed and are their sources' compile.
#[test]
fn the_programs_are_their_sources_signed_compile() {
    use crate::render::pipelines::tests::{compiled, dxc_is_ours};
    for (code, source, file) in [(KEEP, include_str!("../../shaders/rr_water_keep.hlsl"), "rr_water_keep"), (LAY, include_str!("../../shaders/rr_water_lay.hlsl"), "rr_water_lay")] {
        assert!(code.starts_with(b"DXBC") && code[4..20].iter().any(|&b| b != 0), "{file}: compiled with dxil.dll beside dxc.exe");
        let Some(again) = compiled("cs_6_0", source) else { return };
        if !dxc_is_ours() {
            return;
        }
        assert!(again == code, "shaders/{file}.dxil is not this source's compile: make it again as its header says");
    }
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

fn half(h: u16) -> f32 {
    let (e, m) = (i32::from(h >> 10 & 31), f32::from(h & 0x3ff));
    let v = if e == 0 { m * 2f32.powi(-24) } else { (1024.0 + m) * 2f32.powi(e - 25) };
    if h >> 15 != 0 { -v } else { v }
}

/// Halves a texel of a texture of halves.
fn read(gpu: &Gpu, t: &ID3D12Resource, format: DXGI_FORMAT, bytes: u32) -> impl Fn(u32, u32) -> Vec<f32> {
    let buffer = committed(&gpu.device, D3D12_HEAP_TYPE_DEFAULT, (PITCH * SIZE[1]).into(), D3D12_RESOURCE_FLAG_NONE);
    gpu.copy_rows(t, &buffer, format, SIZE, PITCH, false);
    let rows = gpu.read_buffer(&buffer, 0, (PITCH * SIZE[1]).into());
    move |x, y| {
        let at = (y * PITCH + x * bytes) as usize;
        rows[at..at + bytes as usize].chunks_exact(2).map(|b| half(u16::from_le_bytes([b[0], b[1]]))).collect()
    }
}

#[test]
fn the_kept_water_is_laid_over_the_guides_where_it_is_in_front_and_of_the_turn() {
    let Some(gpu) = Gpu::get() else { return };
    let d = &gpu.device;
    let make = |f| texture(d, SIZE, f).unwrap();
    // The engine's: the water up (0, 0, 1: the middle of both numbers) on the right half, roughness 32 of 63; its depth before the scene's,
    // but behind it in the first row.
    let (surface, depth, scene) = (make(SURFACE), make(DEPTH), make(DEPTH));
    fill(&gpu, &surface, SURFACE, 4, |x, _| if x >= 16 { 32 << 24 | 0x80_0800 } else { 0 });
    fill(&gpu, &depth, DEPTH, 4, |_, y| u64::from(if y == 0 { 0.005f32 } else { 0.5f32 }.to_bits()));
    fill(&gpu, &scene, DEPTH, 4, |_, _| u64::from(0.01f32.to_bits()));
    let kept = Kept { size: SIZE, surface: make(SURFACE), depth: make(DEPTH) };
    let mut keep = Pass::new(d, KEEP, 3, 2, 2).unwrap();
    gpu.run(|l| {
        let writes = [(&kept.surface, SURFACE), (&kept.depth, DEPTH)];
        writes.iter().for_each(|w| turn(l, w.0, Is::Home, Is::Written));
        keep.run(d, l, &[SIZE[0], SIZE[1], 2], &[Some((&surface, SURFACE)), Some((&depth, DEPTH))], &writes, [4, 2]);
        writes.iter().for_each(|w| turn(l, w.0, Is::Written, Is::Home));
    });
    // The guides as their own pass left them: a quarter everywhere.
    const GUIDES: [DXGI_FORMAT; 4] = [DXGI_FORMAT_R16G16B16A16_FLOAT, DXGI_FORMAT_R16G16B16A16_FLOAT, DXGI_FORMAT_R16G16B16A16_FLOAT, DXGI_FORMAT_R16_FLOAT];
    let guides = GUIDES.map(make);
    for (g, f) in guides.iter().zip(GUIDES) {
        let bytes = if f == DXGI_FORMAT_R16_FLOAT { 2 } else { 8 };
        fill(&gpu, g, f, bytes, |_, _| 0x3400_3400_3400_3400);
    }
    let words = |turn| {
        let mut w = [0u32; LAY_WORDS];
        w[..4].copy_from_slice(&[SIZE[0], SIZE[1], 0.5f32.to_bits(), 0]);
        w[15] = turn;
        w
    };
    let lay_turn = |turn_now: u32| {
        let taken = Taken { surface: kept.surface.clone(), depth: kept.depth.clone(), turn: turn_now };
        gpu.run(|l| {
            let writes = [0, 1, 2, 3].map(|i| (&guides[i], GUIDES[i]));
            guides.iter().for_each(|g| turn(l, g, Is::Home, Is::Written));
            lay(d, l, &taken, &words(turn_now), (&scene, DEPTH), writes, SIZE).unwrap();
            guides.iter().for_each(|g| turn(l, g, Is::Written, Is::Home));
        });
    };
    // Water of another turn is another frame's: nothing.
    lay_turn(3);
    assert!(read(&gpu, &guides[0], GUIDES[0], 8)(20, 5).iter().all(|&v| v == 0.25));
    lay_turn(2);
    let near = |a: &[f32], b: &[f32]| a.len() == b.len() && a.iter().zip(b).all(|(a, b)| (a - b).abs() < 2e-3);
    let [albedo, specular, normals] = [0, 1, 2].map(|i| read(&gpu, &guides[i], GUIDES[i], 8));
    let hit = read(&gpu, &guides[3], GUIDES[3], 2);
    // Water of this frame's turn, in front: its own surface.
    assert!(near(&albedo(20, 5), &[0.0, 0.0, 0.0, 1.0]), "{:?}", albedo(20, 5));
    assert!(near(&normals(20, 5), &[0.0, 0.0, 1.0, 32.0 / 63.0]), "{:?}", normals(20, 5));
    let s = specular(20, 5);
    assert!(s[0] > 0.0 && s[0] < 0.1 && s[0] == s[1] && s[1] == s[2], "{s:?}");
    assert_eq!(hit(20, 5)[0], 0.0);
    // No water, water behind the scene: the guides as they were.
    for (x, y) in [(5, 5), (20, 0)] {
        assert!(near(&albedo(x, y), &[0.25; 4]) && near(&normals(x, y), &[0.25; 4]) && hit(x, y)[0] == 0.25, "{x}, {y}");
    }
    assert!(gpu.complaints().is_empty(), "{:?}", gpu.complaints());
}
