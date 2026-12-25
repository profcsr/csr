//! FSR Ray Regeneration without the card: what is probed where, the descriptions, the knobs, the camera, the row's machine, and the
//! arithmetic of the two programs (in Rust, `rayregen_pass::mirror`), which are their source's signed compile.
use super::super::rayregen_pass::mirror::*;
use super::super::rayregen_pass::{self as pass, Basis, Split};
use super::*;

#[test]
fn the_variable_reads_on_off_and_auto() {
    assert_eq!(parse_probe(None), Probe::Auto);
    assert_eq!(parse_probe(Some("auto")), Probe::Auto);
    assert_eq!(parse_probe(Some(" ON ")), Probe::On);
    assert_eq!(parse_probe(Some("1")), Probe::On);
    assert_eq!(parse_probe(Some("off")), Probe::Off);
    assert_eq!(parse_probe(Some("0")), Probe::Off);
}

#[test]
fn auto_probes_on_rdna4_only() {
    assert_eq!(not_probed(Probe::Auto, Arch::Rdna4, true), None);
    for arch in [Arch::Rdna2, Arch::Rdna3, Arch::Other] {
        assert!(not_probed(Probe::Auto, arch, true).is_some(), "{arch:?}");
        assert_eq!(not_probed(Probe::On, arch, true), None, "{arch:?}");
    }
    assert!(not_probed(Probe::Off, Arch::Rdna4, true).is_some());
    assert!(not_probed(Probe::Auto, Arch::Rdna2, true).unwrap().contains("rdna2"));
    // Another maker's card: never, whatever is asked.
    for asked in [Probe::Auto, Probe::On] {
        assert!(not_probed(asked, Arch::Other, false).is_some_and(|why| why.contains("not an AMD card")), "{asked:?}");
    }
}

fn loaded(name: &str) -> bool {
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    let wide: Vec<u16> = name.encode_utf16().chain([0]).collect();
    // SAFETY: a text with an end; the handle is only looked at.
    !unsafe { GetModuleHandleW(wide.as_ptr()) }.is_null()
}

/// The RX 6700 XT here (RDNA 2): with the denoiser's file there, nothing is read of it, loaded or asked; on an RDNA 4 card a file that is
/// not AMD's is not loaded either.
#[test]
fn nothing_is_loaded_off_rdna4_and_nothing_unsigned_anywhere() {
    let folder = std::env::temp_dir().join(format!("csr-rayregen-preload-{}", std::process::id()));
    std::fs::create_dir_all(&folder).expect("the folder");
    std::fs::write(folder.join(DLL), b"MZ not a library").expect("a file");
    std::fs::write(folder.join(LOADER), b"MZ not a library").expect("a file");
    let rdna2 = preload_from(&folder, Arch::Rdna2, true);
    let rdna3 = preload_from(&folder, Arch::Rdna3, true);
    let other = preload_from(&folder, Arch::Other, true);
    let nvidia = preload_from(&folder, Arch::Other, false);
    let rdna4 = preload_from(&folder, Arch::Rdna4, true);
    let empty = preload_from(&std::env::temp_dir().join("csr-rayregen-none-there"), Arch::Rdna4, true);
    std::fs::remove_dir_all(&folder).expect("the folder goes");
    for (arch, said) in [("rdna2", &rdna2), ("rdna3", &rdna3)] {
        assert!(said.as_ref().is_err_and(|why| why.contains(arch) && why.contains("RDNA 4")), "{said:?}");
    }
    assert!(other.is_err_and(|why| why.contains("not an AMD RDNA 4 card")));
    assert!(nvidia.is_err_and(|why| why.contains("not an AMD card")));
    assert!(rdna4.is_err_and(|why| why.contains("AMD-signed")));
    assert!(empty.is_err_and(|why| why.contains("is not beside AMD's loader")));
    assert!(!loaded(DLL), "the denoiser is never loaded by the tests");
    // (And nothing of it is known or asked for: the probe never ran.)
    assert!(!available() && known().is_none() && !on() && !filters_wanted_off());
}

#[test]
fn versions_pack_as_the_header_does() {
    assert_eq!(version_of("1.2.1"), Some((1 << 22) | (2 << 12) | 1));
    assert_eq!(version_of("1.0.0"), Some(1 << 22));
    assert_eq!(version_of("v1.1"), Some((1 << 22) | (1 << 12)));
    assert_eq!(version_of(""), None);
    assert_eq!(HEADER_VERSION, version_of("1.2.1").unwrap());
}

#[test]
fn the_description_kinds_are_the_headers() {
    // FFX_API_MAKE_EFFECT_SUB_ID(FFX_API_EFFECT_ID_DENOISER, sub).
    let sub = |s: u64| (0x0005_0000 & 0x00ff_0000) | (s & !0x00ff_0000);
    assert_eq!([CREATE, CONFIGURE_KEYVALUE, DISPATCH_DENOISER, DISPATCH_INDIRECT_DIFFUSE, DISPATCH_INDIRECT_SPECULAR], [0x01, 0x21, 0x41, 0x47, 0x48].map(sub));
    assert_eq!(SIGNALS, 0x30);
    assert_eq!((DISPATCH_RESET, DISPATCH_NON_ENCODED_ALBEDO, CREATE_VALIDATION), (1, 2, 2));
    assert_eq!((KEY_STABILITY_BIAS, KEY_MAX_RADIANCE), (2, 3));
    // (The upscaler's own kinds are others: no description of one is taken for the other's.)
    assert_ne!(CREATE & 0x00ff_0000, 0x0001_0000);
}

#[test]
fn the_descriptions_chain_from_the_dispatch_to_each_signal() {
    let none = Signal { input: fsr::NONE, output: fsr::NONE, checkerboard_origin: 0 };
    let mut specular = DispatchSignal { header: alone(DISPATCH_INDIRECT_SPECULAR), signal: none };
    let diffuse = DispatchSignal { header: Header { kind: DISPATCH_INDIRECT_DIFFUSE, next: &mut specular.header }, signal: none };
    assert_eq!(std::mem::offset_of!(DispatchSignal, signal), 16);
    // SAFETY: the chain just made.
    let second = unsafe { &*diffuse.header.next };
    assert_eq!(second.kind, DISPATCH_INDIRECT_SPECULAR);
    assert!(second.next.is_null());
}

#[test]
fn the_knobs_default_as_the_bridges_found_and_read_their_variables() {
    let none = tuning_from(|_| None);
    assert_eq!((none.stability, none.max_radiance, none.split), (0.5, None, Split::Roughness));
    assert_eq!((none.diffuse_hit, none.bypass, none.validation), (10.0, 1.0, false));
    assert_eq!((max_radiance(&none, true), max_radiance(&none, false)), (Some(100.0), None));
    let set = tuning_from(|name| {
        Some(
            match name {
                "LARP_FSR_RAY_REGEN_STABILITY" => "0.75",
                "LARP_FSR_RAY_REGEN_MAX_RADIANCE" => "0",
                "LARP_FSR_RAY_REGEN_SPLIT" => "albedo",
                "LARP_FSR_RAY_REGEN_DIFFUSE_HIT" => "nan",
                "LARP_FSR_RAY_REGEN_BYPASS" => "0",
                _ => "1",
            }
            .to_owned(),
        )
    });
    assert_eq!((set.stability, set.split, set.diffuse_hit, set.bypass, set.validation), (0.75, Split::Albedo, 10.0, 0.0, true));
    // (0 keeps AMD's own maximum, exposure or not.)
    assert_eq!(max_radiance(&set, true), None);
    assert_eq!(tuning_from(|name| (name == "LARP_FSR_RAY_REGEN_STABILITY").then(|| "3".to_owned())).stability, 0.5);
}

#[test]
fn the_vectors_scale_to_uv_over_the_render_or_the_output() {
    assert_eq!(vector_scales([1280.0, 720.0], [1280, 720], [2560, 1440], false), ([1.0, 1.0], [1.0, 1.0]));
    assert_eq!(vector_scales([2560.0, 1440.0], [1280, 720], [2560, 1440], true), ([1.0, 1.0], [2.0, 2.0]));
    assert_eq!(vector_scales([0.0, -720.0], [1280, 720], [2560, 1440], false).0, [1.0 / 1280.0, -1.0]);
}

/// A camera at `eye`, turned by `angle` about the up axis, looking down -Z when not turned; the projection's depth from `scale`, `bias`.
fn camera(eye: [f32; 3], angle: f32, scale: f32, bias: f32) -> (Matrix, Matrix) {
    let (s, c) = angle.sin_cos();
    // The camera's axes in the world: right, up, back.
    let axes = [[c, 0.0, -s], [0.0, 1.0, 0.0], [s, 0.0, c]];
    let mut world = [[0.0; 4]; 4];
    for (axis, a) in axes.iter().enumerate() {
        for i in 0..3 {
            world[i][axis] = a[i];
        }
        world[3][axis] = -(0..3).map(|i| eye[i] * a[i]).sum::<f32>();
    }
    world[3][3] = 1.0;
    let projection = [[1.2, 0.0, 0.0, 0.0], [0.0, 2.1, 0.0, 0.0], [0.0, 0.0, bias, -1.0], [0.0, 0.0, scale, 0.0]];
    (world, projection)
}

fn times(v: [f32; 4], m: &Matrix) -> [f32; 4] {
    std::array::from_fn(|c| (0..4).map(|r| v[r] * m[r][c]).sum())
}

#[test]
fn the_camera_is_taken_apart_and_turned_left_handed() {
    let eye = [10.0, 2.0, -5.0];
    let (near, far) = (0.5f32, 2000.0f32);
    // Reversed depth: 1 near, 0 far.
    let (bias, scale) = (near / (far - near), far * near / (far - near));
    let (world, projection) = camera(eye, 0.6, scale, bias);
    let c = camera_of(&world, &projection);
    assert!(c.eye.iter().zip(eye).all(|(a, b)| (a - b).abs() < 1e-4), "{:?}", c.eye);
    assert!(camera_usable(&c));
    // A point 30 ahead: +Z 30 in the left-handed view, depth as the projection makes it, the same with either.
    let point: [f32; 3] = std::array::from_fn(|i| eye[i] + 30.0 * c.basis.forward[i]);
    let rh = times(times([point[0], point[1], point[2], 1.0], &world), &projection);
    let lh_view = times([point[0], point[1], point[2], 1.0], &c.view);
    let lh = times(lh_view, &c.projection);
    assert!((lh_view[2] - 30.0).abs() < 1e-3, "{lh_view:?}");
    assert!((0..4).all(|i| (rh[i] - lh[i]).abs() < 1e-3), "{rh:?} {lh:?}");
    let d = rh[2] / rh[3];
    assert!((linear(d, c.depth) - 30.0).abs() < 1e-2, "{}", linear(d, c.depth));
    // Bounds by the projection's ends; the sky at its far plane.
    let (bounds, sky) = depth_bounds(c.depth, [near, far]).unwrap();
    assert!((bounds[0] - near * 0.5).abs() < 1e-4 && (bounds[1] - far * 0.999).abs() < 0.1 && (sky - far * 0.999).abs() < 0.1, "{bounds:?} {sky}");
    // Infinitely far (0 at infinity): the sky only where depth says so, the far bound by the description's planes.
    let (bounds, sky) = depth_bounds([near, 0.0], [near, 5000.0]).unwrap();
    assert_eq!((bounds, sky), ([near * 0.5, 5000.0 * 0.999], f32::MAX));
    assert!(depth_bounds([0.0, 0.0], [0.1, 1.0]).is_none());
    // Not a camera the denoiser can take.
    let mut bad = c;
    bad.view[1][2] = f32::NAN;
    assert!(!camera_usable(&bad));
    let mut bad = c;
    bad.basis.forward = [0.0; 3];
    assert!(!camera_usable(&bad));
}

#[test]
fn the_row_turns_on_falls_back_breaks_and_comes_back() {
    let mut m = Machine::default();
    assert!(!m.runs(), "off by default");
    m.ask(true);
    assert!(m.runs() && m.need_reset);
    assert!(m.reset(false, false) && !m.reset(false, false) && m.reset(true, false) && m.reset(false, true));
    // A menu: said once, the history starts anew after it.
    assert_eq!(m.raw("no camera"), Said::Raw("no camera".into()));
    assert_eq!(m.raw("no camera"), Said::Nothing);
    assert!(m.reset(false, false));
    assert_eq!(m.denoised(), Said::Active);
    assert_eq!(m.denoised(), Said::Nothing);
    // Refused three times in a row: off, and said once.
    assert!(matches!(m.refused("1"), Said::Raw(_)));
    assert_eq!(m.denoised(), Said::Active);
    assert!(matches!(m.refused("1"), Said::Raw(_)) && m.refused("1") == Said::Nothing);
    assert!(matches!(m.refused("1"), Said::Broken(_)) && !m.runs());
    assert_eq!(m.broke("again"), Said::Nothing);
    // Off and on: it tries anew.
    m.ask(false);
    assert!(!m.runs());
    m.ask(true);
    assert!(m.runs() && m.broken.is_none() && m.failures == 0 && m.need_reset && !m.denoised);
    assert!(matches!(m.broke("no programs"), Said::Broken(_)) && !m.runs());
}

#[test]
fn off_by_default_and_nothing_asked_while_off() {
    assert!(!on() && !filters_wanted_off());
    assert!(held(&SLOT).denoiser.is_none());
}

// ---- The two programs ---------------------------------------------------------------------------------------------------------------------

const SOURCE: &str = include_str!("../../shaders/rayregen.hlsl");

#[test]
fn the_constants_follow_the_programs_layout() {
    let b = |k: f32| Basis { right: [k, k + 1.0, k + 2.0], up: [k + 3.0, k + 4.0, k + 5.0], forward: [k + 6.0, k + 7.0, k + 8.0], projection: [k + 9.0, k + 10.0] };
    let p = pass::Params {
        size: [1280, 720],
        flags: pass::HAS_PREVIOUS | pass::HAS_REACTIVE,
        split: Split::Roughness,
        depth: [0.1, 0.002],
        pre_exposure: 2.0,
        diffuse_hit: 10.0,
        mv_scale: [1.0, 1.0],
        mv_texel: [1.5, 1.5],
        bypass_gain: 1.0,
        static_mv_error: 0.01,
        far_bound: 900.0,
        camera: b(0.0),
        previous: b(100.0),
        position_delta: [7.0, 8.0, 9.0],
    };
    let w = pass::constants(&p);
    let f = |i: usize| f32::from_bits(w[i]);
    assert_eq!(&w[..4], &[1280, 720, 5, 2]);
    assert_eq!((f(4), f(5), f(6), f(7)), (0.1, 0.002, 2.0, 10.0));
    assert_eq!((f(10), f(12), f(13), f(14), f(15)), (1.5, 1.0, 0.01, 900.0, pass::SPECULAR_HIT));
    assert_eq!((f(16), f(19), f(20), f(23), f(24), f(27)), (0.0, 9.0, 3.0, 10.0, 6.0, 0.0));
    assert_eq!((f(28), f(31), f(35), f(36)), (100.0, 109.0, 110.0, 106.0));
    assert_eq!((f(40), f(41), f(42), f(43)), (7.0, 8.0, 9.0, 0.0));
    // The fields in the program's order, each once, one word each but the vectors.
    let fields = [
        "uint width;", "uint height;", "uint flags;", "uint split_mode;", "float depth_scale;", "float depth_bias;", "float pre_exposure;",
        "float diffuse_hit;", "float2 mv_scale;", "float2 mv_texel;", "float bypass_gain;", "float static_mv_error;", "float far_bound;",
        "float specular_hit;", "float3 camera_right;", "float projection_x;", "float3 camera_up;", "float projection_y;", "float3 camera_forward;",
        "float padding0;", "float3 prev_right;", "float prev_projection_x;", "float3 prev_up;", "float prev_projection_y;", "float3 prev_forward;",
        "float padding1;", "float3 position_delta;", "float padding2;",
    ];
    let at: Vec<_> = fields.iter().map(|o| SOURCE.find(o).unwrap_or_else(|| panic!("{o}"))).collect();
    assert!(at.windows(2).all(|w| w[0] < w[1]));
    let words: usize = fields.iter().map(|f| if f.starts_with("float3") { 3 } else if f.starts_with("float2") { 2 } else { 1 }).sum();
    assert_eq!(words, pass::WORDS);
    for bit in ["(flags & 1u)", "(flags & 2u)", "(flags & 4u)"] {
        assert!(SOURCE.contains(bit), "{bit}");
    }
    assert_eq!((pass::HAS_PREVIOUS, pass::HAS_EXPOSURE, pass::HAS_REACTIVE), (1, 2, 4));
    for line in [
        "static const float MIN_ALBEDO = 0.02;",
        "static const float MIN_TOTAL_ALBEDO = 0.004;",
        "static const float MAX_HALF = 65000.0;",
        "static const float3 LUMA = float3(0.2126, 0.7152, 0.0722);",
    ] {
        assert!(SOURCE.contains(line), "{line}");
    }
    assert_eq!((pass::MIN_ALBEDO, pass::MIN_TOTAL_ALBEDO, pass::MAX_HALF, pass::LUMA), (0.02, 0.004, 65000.0, [0.2126, 0.7152, 0.0722]));
}

#[test]
fn the_octahedral_encoding_inverts_amds_decoder_in_0_1() {
    let n = 4000;
    let mut worst = 0.0f32;
    for i in 0..n {
        let z = 1.0 - 2.0 * (i as f32 + 0.5) / n as f32;
        let r = (1.0 - z * z).sqrt();
        let phi = i as f32 * 2.399_963;
        let d = [r * phi.cos(), r * phi.sin(), z];
        let e = oct_encode(d);
        assert!((0.0..=1.0).contains(&e[0]) && (0.0..=1.0).contains(&e[1]), "{e:?}");
        let back = oct_decode(e);
        worst = worst.max((d[0] * back[0] + d[1] * back[1] + d[2] * back[2]).clamp(-1.0, 1.0).acos());
    }
    assert!(worst < 1e-3, "worst {worst} rad");
    assert_eq!(oct_encode([0.0, 0.0, 1.0]), [0.5, 0.5]);
    assert!(oct_decode(oct_encode([0.0, 0.0, -1.0]))[2] < -0.9999);
    // Normals on an axis below the equator (AMD's sample's sign() folds them wrong).
    for n in [[0.0f32, 0.6, -0.4], [-0.3, 0.0, -0.7], [0.0, -1.0, 0.0], [1.0, 0.0, 0.0]] {
        let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
        let n = n.map(|v| v / l);
        let back = oct_decode(oct_encode(n));
        assert!((0..3).all(|i| (back[i] - n[i]).abs() < 1e-5), "{n:?} -> {back:?}");
    }
    assert!(SOURCE.contains("n.x >= 0.0 ? 1.0 : -1.0") && SOURCE.contains("n.xy = (1.0 - abs(n.yx)) * k;"));
}

/// Whatever the split, a texel the denoiser leaves as it was comes back as the engine's colour: the signals multiplied back plus what went
/// around.
#[test]
fn split_signals_compose_back_to_the_picture() {
    let mut seed = 0x2545_f491_u32;
    let mut next = move || {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        (seed as f32) / (u32::MAX as f32)
    };
    for split_mode in [Split::Albedo, Split::Specular, Split::Roughness] {
        for _ in 0..2000 {
            let colour = [next() * 40.0 - 2.0, next() * 4000.0, next() * 0.01];
            let diffuse = [next(), next(), next() * 0.03];
            let specular = [next() * 0.1, next() * 0.5, next()];
            let (rough, beta, scale) = (next(), if next() > 0.5 { next() } else { 0.0 }, 0.05 + next() * 4.0);
            let Some((ld, ls, around)) = split(split_mode, colour, diffuse, specular, rough, beta, scale) else { continue };
            assert!(ld.iter().chain(&ls).all(|v| v.is_finite() && *v >= 0.0 && *v <= pass::MAX_HALF));
            let back = compose_texel(split_mode, ld, ls, around, diffuse, specular, scale);
            for i in 0..3 {
                assert!((back[i] - colour[i]).abs() <= 1e-4 * colour[i].abs().max(1.0), "{split_mode:?} {colour:?} -> {back:?}");
            }
        }
    }
    // No albedo: the texel keeps the engine's colour.
    assert!(split(Split::Roughness, [1.0; 3], [0.0; 3], [0.001; 3], 0.5, 0.0, 1.0).is_none());
}

#[test]
fn the_split_by_roughness_sends_smooth_texels_to_the_specular_signal() {
    let (diffuse, specular) = ([0.5; 3], [0.04; 3]);
    let (ld, ls, _) = split(Split::Roughness, [1.0; 3], diffuse, specular, 0.05, 0.0, 1.0).unwrap();
    assert!(ld == [0.0; 3] && ls[0] > 0.0);
    assert!(split(Split::Roughness, [1.0; 3], diffuse, specular, 0.9, 0.0, 1.0).unwrap().0[0] > 0.0);
    assert_eq!(split(Split::Specular, [1.0; 3], diffuse, specular, 0.9, 0.0, 1.0).unwrap().0, [0.0; 3]);
    assert!(diffuse_weight(Split::Albedo, 0.7, 0.0) == 0.7 && modulation(Split::Albedo, diffuse, specular).is_some());
    // The reactive share goes around the denoiser.
    assert_eq!(split(Split::Albedo, [1.0; 3], diffuse, specular, 0.9, 1.0, 1.0).unwrap(), ([0.0; 3], [0.0; 3], [1.0; 3]));
    assert_eq!((Split::parse(None), Split::parse(Some(" Albedo ")), Split::parse(Some("1"))), (Split::Roughness, Split::Albedo, Split::Specular));
}

#[test]
fn a_still_point_reprojects_with_the_depth_delta_of_the_cameras_move() {
    // Looking down +X (right +Y, up +Z), 90 degrees across and up.
    let camera = Basis { right: [0.0, 1.0, 0.0], up: [0.0, 0.0, 1.0], forward: [1.0, 0.0, 0.0], projection: [1.0, 1.0] };
    // The camera moved 2 forward: the previous one was 2 behind (PreviousPosition - CurrentPosition).
    let (delta, uv) = depth_delta([0.5, 0.5], 10.0, &camera, &camera, [-2.0, 0.0, 0.0]).unwrap();
    assert!((delta - 2.0).abs() < 1e-5 && (uv[0] - 0.5).abs() < 1e-6 && (uv[1] - 0.5).abs() < 1e-6);
    // Off centre the point was nearer the middle before: the vector points inwards.
    let (_, uv) = depth_delta([0.75, 0.25], 10.0, &camera, &camera, [-2.0, 0.0, 0.0]).unwrap();
    assert!(uv[0] < 0.75 && uv[0] > 0.5 && uv[1] > 0.25 && uv[1] < 0.5, "{uv:?}");
    // Behind the previous camera: none.
    assert!(depth_delta([0.5, 0.5], 1.0, &camera, &camera, [5.0, 0.0, 0.0]).is_none());
}

/// The programs we embed are signed and are their source's compile (`dxc -T cs_6_0`, as the source's header says).
#[test]
fn the_programs_are_their_sources_signed_compile() {
    use crate::render::pipelines::tests::{DXC, dxc_is_ours};
    let embedded: [(&str, &[u8]); 2] =
        [("prepass", include_bytes!("../../shaders/rayregen_prepass.dxil")), ("compose", include_bytes!("../../shaders/rayregen_compose.dxil"))];
    for (_, code) in embedded {
        assert!(code.starts_with(b"DXBC") && code[4..20].iter().any(|&b| b != 0), "compiled with dxil.dll beside dxc.exe");
    }
    if !std::path::Path::new(DXC).exists() {
        eprintln!("skipped: no dxc at {DXC}");
        return;
    }
    if !dxc_is_ours() {
        return;
    }
    let hlsl = concat!(env!("CARGO_MANIFEST_DIR"), "/shaders/rayregen.hlsl");
    for (entry, code) in embedded {
        let out = std::env::temp_dir().join(format!("csr-rayregen-{entry}-{}.dxil", std::process::id()));
        let run = std::process::Command::new(DXC).args(["-T", "cs_6_0", "-E", entry, "-Fo"]).arg(&out).arg(hlsl).output().unwrap();
        assert!(run.status.success(), "dxc: {}", String::from_utf8_lossy(&run.stderr));
        let again = std::fs::read(&out).unwrap();
        let _ = std::fs::remove_file(&out);
        assert!(again == code, "shaders/rayregen_{entry}.dxil is not this source's compile: make it again as its header says");
    }
}
