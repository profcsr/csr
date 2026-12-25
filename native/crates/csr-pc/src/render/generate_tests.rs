use super::*;

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

/// A pace after some frames of `every` milliseconds, and when the last of them was.
fn steady(every: u64) -> (Pace, Instant) {
    let start = Instant::now();
    let mut pace = Pace::default();
    (0..=20).for_each(|i| pace.frame(start + ms(i * every)));
    (pace, start + ms(20 * every))
}

#[test]
fn a_frame_s_pictures_come_at_even_steps_and_its_own_last() {
    for each in 1..=3 {
        let (mut pace, now) = steady(24);
        pace.plan(now, each, 7);
        assert!(!pace.begins(6, now + ms(1)), "the first is not made yet");
        assert!(pace.begins(7, now + ms(2)));
        let step = ms(24) / (each + 1);
        for k in 1..=each {
            let at = now + ms(2) + step * k;
            assert_eq!(pace.next(), Some(at));
            assert_eq!(pace.due(at - Duration::from_micros(1)), None);
            assert_eq!(pace.due(at), Some(if k == each { One::Real } else { One::Generated(k as usize) }));
        }
        assert!(pace.next().is_none() && !pace.over());
    }
}

#[test]
fn a_card_that_is_late_does_not_put_the_engine_s_own_behind_the_next_frame() {
    for each in 1..=3 {
        let (mut pace, now) = steady(30);
        pace.plan(now, each, 7);
        assert!(pace.begins(0, now + ms(29)));
        let last = pace.waiting.back().unwrap();
        assert!(last.1 == One::Real && last.0 < now + ms(30), "{each}");
    }
}

#[test]
fn late_pictures_are_left_out_but_never_the_engine_s_own() {
    let (mut pace, now) = steady(24);
    pace.plan(now, 3, 1);
    assert!(pace.begins(1, now));
    assert_eq!(pace.due(now + ms(13)), Some(One::Generated(2)));
    assert_eq!(pace.due(now + ms(13)), None);
    assert!(pace.over(), "the next frame comes before it was shown");
    pace.plan(now, 3, 1);
    assert!(pace.begins(1, now));
    assert_eq!(pace.due(now + ms(90)), Some(One::Real));
    assert_eq!((pace.due(now + ms(90)), pace.over()), (None, false));
}

#[test]
fn one_hitch_hardly_changes_the_steps() {
    let (mut pace, now) = steady(20);
    pace.frame(now + ms(5000));
    assert!(pace.every <= ms(90));
    (1..=8).for_each(|i| pace.frame(now + ms(5000 + 20 * i)));
    assert!(pace.every < ms(21) && pace.every >= ms(20));
}

use crate::render::fgswitch::{Owner, Way as Buffers};

/// The window's buffers are ours, and nothing is to be made anew.
const NO_CHAIN: Buffers = Buffers::stays(Owner::Ours);
const INTELS: Buffers = Buffers::stays(Owner::Intel);
const AMDS: Buffers = Buffers::stays(Owner::Amd);

fn allowed(asked: (u32, Generator), offered: &Result<u32, String>, xess: &Result<u32, String>) -> Result<u32, String> {
    let way = if asked.1 == Generator::Xess { INTELS } else { NO_CHAIN };
    allowed_with(asked, offered, xess, &Err("no FSR".to_owned()), way)
}

#[test]
fn what_is_asked_for_is_what_the_card_offers_at_the_most() {
    let no_xess = Err("not chosen".to_owned());
    assert_eq!(allowed((3, Generator::Dlss), &Ok(1), &no_xess), Ok(1));
    assert_eq!(allowed((2, Generator::Dlss), &Ok(3), &no_xess), Ok(2));
    let none = Err("an old card".to_owned());
    assert_eq!(allowed((0, Generator::Dlss), &none, &no_xess), Ok(0));
    assert_eq!(allowed((1, Generator::Dlss), &none, &no_xess), none);
}

#[test]
fn mvfg_makes_up_to_five_on_any_card_and_not_through_another_s_swap_chain() {
    let (none, no_xess) = (Err("not an NVIDIA card".to_owned()), Err("not chosen".to_owned()));
    assert_eq!(allowed((5, Generator::Mvfg), &none, &no_xess), Ok(5));
    assert_eq!(allowed((9, Generator::Mvfg), &none, &no_xess), Ok(crate::render::mvfg::MOST));
    assert_eq!(allowed((0, Generator::Mvfg), &none, &no_xess), Ok(0));
    assert!(allowed_with((1, Generator::Mvfg), &none, &Ok(1), &Ok(1), INTELS).is_err());
    assert!(allowed_with((1, Generator::Mvfg), &none, &no_xess, &Ok(1), AMDS).is_err());
    // XeSS is never asked for more than 4x, whatever the menu says.
    assert_eq!(allowed((5, Generator::Xess), &none, &Ok(5)), Ok(3));
}

#[test]
fn xess_makes_what_its_swap_chain_offers_whatever_dlss_does() {
    let none = Err("not an NVIDIA card".to_owned());
    // 2x on an AMD or NVIDIA card; 3x and 4x on Intel's, or with the private unlock.
    assert_eq!(allowed((1, Generator::Xess), &none, &Ok(1)), Ok(1));
    assert_eq!(allowed((3, Generator::Xess), &none, &Ok(1)), Ok(1));
    assert_eq!(allowed((3, Generator::Xess), &none, &Ok(3)), Ok(3));
    assert_eq!(allowed((0, Generator::Xess), &none, &Ok(1)), Ok(0), "off changes nothing");
    let not_loaded = Err("XeSS: no libxess_fg.dll".to_owned());
    assert_eq!(allowed_with((1, Generator::Xess), &Ok(3), &not_loaded, &Ok(1), NO_CHAIN), not_loaded);
    // DLSS asked for, with XeSS not presenting: DLSS's own answer.
    assert_eq!(allowed((1, Generator::Dlss), &Ok(3), &Ok(1)), Ok(1));
}

#[test]
fn ditto_makes_one_to_a_frame_by_our_pacer_only() {
    let (none, ditto, no_xess) = (Err("not an NVIDIA card".to_owned()), Ok(1), Err("not chosen".to_owned()));
    assert_eq!(allowed_with((3, Generator::Ditto), &none, &no_xess, &ditto, NO_CHAIN), Ok(1));
    assert_eq!(allowed_with((0, Generator::Ditto), &none, &no_xess, &ditto, NO_CHAIN), Ok(0));
    let missing = Err("no amd_fidelityfx_dx12.dll".to_owned());
    assert_eq!(allowed_with((1, Generator::Ditto), &none, &no_xess, &missing, NO_CHAIN), missing);
    // Never on AMD's or Intel's swap chain: it waits for our buffers.
    assert!(allowed_with((1, Generator::Ditto), &none, &no_xess, &ditto, AMDS).is_err());
    assert!(allowed_with((1, Generator::Ditto), &none, &Ok(1), &ditto, INTELS).is_err());
    assert_eq!(Generator::Ditto.name(), "DittoSR");
}

#[test]
fn fsr_makes_one_to_a_frame_on_its_swap_chain_or_by_our_pacer() {
    let (none, fsr) = (Err("not an NVIDIA card".to_owned()), Ok(1));
    let no_xess = Err("not chosen".to_owned());
    // 2x, whatever is asked for; off changes nothing.
    assert_eq!(allowed_with((3, Generator::Fsr), &none, &no_xess, &fsr, NO_CHAIN), Ok(1));
    assert_eq!(allowed_with((0, Generator::Fsr), &none, &no_xess, &fsr, NO_CHAIN), Ok(0));
    let missing = Err("no amd_fidelityfx_framegeneration_dx12.dll".to_owned());
    assert_eq!(allowed_with((1, Generator::Fsr), &Ok(3), &no_xess, &missing, NO_CHAIN), missing);
    // On AMD's swap chain FSR goes on; DLSS waits for ours.
    assert_eq!(allowed_with((1, Generator::Fsr), &Ok(3), &no_xess, &fsr, AMDS), Ok(1));
    assert!(allowed_with((1, Generator::Dlss), &Ok(3), &no_xess, &fsr, AMDS).is_err());
    // While Intel's presents, FSR waits as well.
    assert!(allowed_with((1, Generator::Fsr), &none, &Ok(1), &fsr, INTELS).is_err());
}

#[test]
fn nothing_generates_while_the_window_s_buffers_are_to_be_made_anew() {
    let (offered, xess, fsr) = (Ok(3), Ok(1), Ok(1));
    // XeSS chosen on our buffers: nothing until Intel's are there; then XeSS.
    let to_intel = Buffers { now: Owner::Ours, wanted: Owner::Intel, pending: true };
    let said = allowed_with((1, Generator::Xess), &offered, &xess, &fsr, to_intel).unwrap_err();
    assert!(said.contains("XeSS starts") && said.contains("Intel's"), "{said}");
    assert_eq!(allowed_with((1, Generator::Xess), &offered, &xess, &fsr, INTELS), Ok(1));
    // MVFG chosen on Intel's: not through Intel's swap chain, and at once on ours.
    let to_ours = Buffers { now: Owner::Intel, wanted: Owner::Ours, pending: true };
    assert!(allowed_with((2, Generator::Mvfg), &offered, &xess, &fsr, to_ours).is_err());
    assert_eq!(allowed_with((2, Generator::Mvfg), &offered, &xess, &fsr, NO_CHAIN), Ok(2));
    // Off is off at once, whatever is still to be made.
    assert_eq!(allowed_with((0, Generator::Mvfg), &offered, &xess, &fsr, to_ours), Ok(0));
    // AMD's swap chain refused (tried, not still to come): FSR by our pacer.
    let refused = Buffers { now: Owner::Ours, wanted: Owner::Amd, pending: false };
    assert_eq!(allowed_with((1, Generator::Fsr), &offered, &xess, &fsr, refused), Ok(1));
    // Intel's refused: why, not a wait.
    let refused = Buffers { now: Owner::Ours, wanted: Owner::Intel, pending: false };
    let no = Err("XeSS: its swap chain could not be made".to_owned());
    assert_eq!(allowed_with((1, Generator::Xess), &offered, &no, &fsr, refused), no);
}

#[test]
fn the_generator_not_said_is_dlss_where_the_driver_offers_it_else_fsr() {
    assert_eq!(generator_of(0, Some(&Ok(3))), Generator::Dlss);
    assert_eq!(generator_of(0, Some(&Err("an AMD card".into()))), Generator::Fsr);
    assert_eq!(generator_of(0, None), Generator::Fsr);
    assert_eq!([1, 2, 3, 4, 5].map(|n| generator_of(n, None)), [Generator::Dlss, Generator::Fsr, Generator::Xess, Generator::Mvfg, Generator::Ditto]);
}

fn seen(asked: (u32, Generator), wanted: Result<u32, String>) -> Seen {
    Seen { asked, wanted, pending: None, needs_upscaler: None, running: false, xess: None, fsr: None }
}

#[test]
fn the_row_says_what_runs_now_and_what_it_waits_for() {
    // Off.
    assert_eq!(say(&seen((0, Generator::Xess), Ok(0))), "Frame generation is off");
    let off = Seen { pending: Some(Owner::Ours), ..seen((0, Generator::Xess), Ok(0)) };
    assert!(say(&off).contains("become ours again in a moment"));
    // XeSS 2x, running, as Intel says.
    let xess = Seen { xess: Some(("2.1.0".into(), 2)), running: true, ..seen((1, Generator::Xess), Ok(1)) };
    assert_eq!(say(&xess), "XeSS 2.1.0 2x running");
    // 3x asked on a card where Intel makes one: says so.
    let capped = Seen { xess: Some(("2.1.0".into(), 2)), ..seen((2, Generator::Xess), Ok(1)) };
    assert_eq!(say(&capped), "XeSS 2.1.0 2x running (3x asked; 2x is the most here)");
    // Chosen, not yet generating: waiting for the next frame.
    assert_eq!(say(&seen((1, Generator::Xess), Ok(1))), "XeSS 2x: waiting for the next frame it can be made of");
    assert_eq!(say(&Seen { running: true, ..seen((2, Generator::Mvfg), Ok(2)) }), "MVFG 3x running");
    // The window's buffers to be made anew first.
    let pending = Seen { pending: Some(Owner::Intel), ..seen((1, Generator::Xess), Err("XeSS starts once...".into())) };
    assert!(say(&pending).starts_with("XeSS 2x starts in a moment"), "{}", say(&pending));
    // No upscaler of ours: the press that turns FSR on, before anything else.
    let needs = Seen { needs_upscaler: Some(Some("fsr")), pending: Some(Owner::Intel), ..seen((1, Generator::Xess), Ok(1)) };
    assert_eq!(say(&needs), "XeSS 2x needs FSR, DLSS, XeSS or DittoSR upscaling: press Enter here to turn FSR on");
    let none = Seen { needs_upscaler: Some(None), ..seen((1, Generator::Fsr), Ok(1)) };
    assert!(say(&none).contains("none of them is to be had"));
    // Why not, and a cutscene's rest.
    assert_eq!(say(&seen((1, Generator::Dlss), Err("an AMD card".into()))), "No frame generation: an AMD card");
    assert_eq!(say(&seen((1, Generator::Mvfg), Ok(0))), "Frame generation rests while a cutscene plays");
    // FSR on AMD's swap chain says it itself while it runs.
    let amd = Seen { running: true, fsr: Some("Frame generation: 2x by FSR 4.0.2 on AMD's swap chain".into()), ..seen((1, Generator::Fsr), Ok(1)) };
    assert_eq!(say(&amd), "Frame generation: 2x by FSR 4.0.2 on AMD's swap chain");
}

#[test]
fn the_panels_are_told_who_generates_which_way_and_how_many() {
    assert_eq!(running_of(Generator::Fsr, 1, Owner::Amd), Running { generator: "FSR", way: "AMD's swap chain", times: 2 });
    assert_eq!(running_of(Generator::Fsr, 1, Owner::Ours), Running { generator: "FSR", way: "our pacer", times: 2 });
    assert_eq!(running_of(Generator::Mvfg, 4, Owner::Ours), Running { generator: "MVFG", way: "our pacer", times: 5 });
    assert_eq!(running_of(Generator::Dlss, 3, Owner::Ours).way, "our pacer");
}

#[test]
fn copies_go_to_a_free_slot_that_fits_and_never_to_a_held_one() {
    let pool: Vec<Arc<u32>> = vec![Arc::new(1), Arc::new(2), Arc::new(1)];
    // All free: the first that fits.
    assert_eq!(copy_slot(&pool, |&v| v == 1), Some(CopySlot::Reuse(0)));
    assert_eq!(copy_slot(&pool, |&v| v == 2), Some(CopySlot::Reuse(1)));
    // Held by a reader: passed over.
    let reader = pool[0].clone();
    assert_eq!(copy_slot(&pool, |&v| v == 1), Some(CopySlot::Reuse(2)));
    // Of other sizes: a free one made again in its place (the last free one).
    assert_eq!(copy_slot(&pool, |&v| v == 3), Some(CopySlot::Replace(2)));
    // None free: one more slot.
    let readers = [pool[1].clone(), pool[2].clone()];
    assert_eq!(copy_slot(&pool, |&v| v == 1), Some(CopySlot::New));
    drop((reader, readers));
    assert_eq!(copy_slot(&[] as &[Arc<u32>], |_| true), Some(CopySlot::New));
    // Every slot held: none.
    let full: Vec<Arc<u32>> = (0..COPY_SLOTS as u32).map(Arc::new).collect();
    let all = full.clone();
    assert_eq!(copy_slot(&full, |&v| v == 0), None);
    drop(all);
    assert_eq!(copy_slot(&full, |&v| v == 0), Some(CopySlot::Reuse(0)));
}

#[test]
fn the_first_frames_of_the_world_are_held_on_newer_amd_cards_only() {
    assert_eq!(hold_frames(None, true), 120);
    assert_eq!(hold_frames(None, false), 0);
    assert_eq!(hold_frames(Some("0"), true), 0);
    assert_eq!(hold_frames(Some(" 240 "), false), 240);
    assert_eq!(hold_frames(Some("garbage"), true), 120);
    let run = |frames: Vec<bool>, n| {
        let mut hold = Hold::START;
        frames.into_iter().map(|inputs| hold.step(inputs, n)).collect::<Vec<_>>()
    };
    // A menu, then the world: the first 120 with inputs held, none without.
    let r = run([vec![false; 200], vec![true; 300]].concat(), 120);
    assert!(r[..200].iter().all(|&h| !h) && r[200..320].iter().all(|&h| h) && r[320..].iter().all(|&h| !h));
    // A short gap holds nothing again; a load does.
    let short = [vec![true; 20], vec![false; HOLD_GAP as usize], vec![true; 20]].concat();
    assert_eq!(run(short, 5).iter().filter(|&&h| h).count(), 5);
    let long = [vec![true; 20], vec![false; HOLD_GAP as usize + 1], vec![true; 20]].concat();
    assert_eq!(run(long, 5).iter().filter(|&&h| h).count(), 10);
    // Turned on in the world: not held.
    let mut hold = Hold::START;
    hold.off();
    assert!(!hold.step(true, 120));
    assert!(run(vec![true; 50], 0).iter().all(|&h| !h));
}

const SAID: Said =
    Said { render: [64, 32], vectors_size: [64, 32], vectors_scale: [1.0; 2], jitter: [0.0; 2], reset: false, planes: [900.0, 0.2], fov: 1.0, inverted: true, vectors_jittered: false };

#[test]
fn inputs_reach_the_present_after_their_list_and_keep_a_reset() {
    let Some(gpu) = crate::render::testgpu::Gpu::get() else { return };
    let one = || texture(&gpu.device, &plain([64, 32], DXGI_FORMAT_R16G16_FLOAT, D3D12_RESOURCE_FLAG_NONE)).unwrap();
    let copies = Arc::new(Copies { depth: one(), vectors: one(), of: [(64, 32, 34); 2] });
    let inputs = |x: f32, reset| Inputs { copies: copies.clone(), said: Said { reset, jitter: [x, 0.0], ..SAID }, view: None, consumed: Default::default() };
    let mut way = Way { pending: Vec::new(), ran: None };
    let x = |i: &Option<Inputs>| i.as_ref().map(|i| (i.said.jitter[0], i.said.reset));
    way.recorded(10, inputs(1.0, true));
    way.recorded(11, inputs(2.0, false));
    way.ran(9);
    assert_eq!(x(&way.ran), None, "another list");
    way.ran(10);
    assert_eq!(x(&way.ran), Some((1.0, true)));
    way.ran(11);
    assert_eq!(x(&way.ran.take()), Some((2.0, true)), "nobody showed the first");
    way.ran(11);
    assert_eq!(x(&way.ran), None);
    (0..50).for_each(|n| way.recorded(n, inputs(0.0, false)));
    assert_eq!(way.pending.len(), 8);
}

fn camera_at(at: [f32; 3], yaw: f32) -> Camera {
    let (s, c) = yaw.sin_cos();
    Camera { matrix: [[c, 0.0, -s, 0.0], [0.0, 1.0, 0.0, 0.0], [s, 0.0, c, 0.0], [at[0], at[1], at[2], 1.0]], near: 0.2, far: 900.0, degrees: 60.0, aspect: 1.5 }
}

/// For whoever turns a picture.
pub(in super::super) const SAID_SMALL: Said = Said { render: [640, 360], vectors_size: [640, 360], ..SAID };

/// For whoever tries the window with it.
pub(in super::super) const SAID_LARGE: Said = Said { render: [1280, 720], vectors_size: [1280, 720], ..SAID };

pub(in super::super) fn view_at(x: f32) -> View {
    View::of(&camera_at([x, 0.0, 0.0], 0.0), [900.0, 0.2], 60f32.to_radians(), true).unwrap()
}

#[test]
fn a_point_is_where_the_other_camera_sees_it() {
    let fov = 60f32.to_radians();
    let view = |at, yaw| View::of(&camera_at(at, yaw), [900.0, 0.2], fov, true).unwrap();
    let (a, b) = (view([10.0, 2.0, 5.0], 0.1), view([10.5, 2.0, 4.0], 0.15));
    let through = |p: [f64; 4], m: &M4| -> [f64; 4] { std::array::from_fn(|j| (0..4).map(|i| p[i] * m[i][j]).sum()) };
    let flat = |p: [f64; 4]| [p[0] / p[3], p[1] / p[3], p[2] / p[3]];
    let sees = |v: &View, p| flat(through(through(p, &v.from_world), &v.to_clip));
    let point = [12.0, 3.0, -20.0, 1.0];
    let (from, want) = (sees(&a, point), sees(&b, point));
    assert!(from[2] > 0.0 && from[2] < 1.0);
    let got = flat(through([from[0], from[1], from[2], 1.0], &a.to(&b)));
    assert!(got.iter().zip(want).all(|(g, w)| (g - w).abs() < 1e-5), "{got:?} {want:?}");
    // Not the upscaler's camera, or none at all.
    assert!(View::of(&camera_at([0.0; 3], 0.0), [900.0, 0.1], fov, true).is_none());
    assert!(View::of(&camera_at([0.0; 3], 0.0), [900.0, 0.2], fov * 1.1, true).is_none());
    assert!(View::of(&camera_at([f32::NAN; 3], 0.0), [900.0, 0.2], fov, true).is_none());
}

#[test]
fn history_starts_anew_after_100_ms_and_three_frames() {
    let ms = |n: u64| Duration::from_millis(n);
    // Over 100 ms, and over three usual frames.
    assert!(!is_gap(ms(100), None));
    assert!(is_gap(ms(101), None));
    assert!(!is_gap(ms(99), Some(ms(33))));
    assert!(is_gap(ms(101), Some(ms(33))));
    assert!(!is_gap(ms(120), Some(ms(40))));
    assert!(is_gap(ms(121), Some(ms(40))));
    // The clock: the first frame has none before it; a steady 33 ms is no gap; a 150 ms hitch is, and leaves the usual time as it was.
    let t = Instant::now();
    let mut clock = GapClock::default();
    assert_eq!(clock.step(t), None);
    let mut at = t;
    for _ in 0..20 {
        at += ms(33);
        assert_eq!(clock.step(at), None);
    }
    assert_eq!(clock.usual, Some(ms(33)));
    at += ms(150);
    assert_eq!(clock.step(at), Some(ms(150)));
    assert_eq!(clock.usual, Some(ms(33)));
    at += ms(33);
    assert_eq!(clock.step(at), None);
}
