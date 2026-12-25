//! Generated pictures between the engine's frames: how many are wanted and by whom, what of a frame they are made of, and when each is shown.
//!
//! A generator needs three things of each frame: its depth and how its points moved, which the engine names when it has its picture made as large as
//! the screen and may write again before that is shown, so they are copied there ([`copied`]); its camera, read at the same place ([`camera`]); and
//! the picture itself, at the present (`screen_generated.rs`). The engine records the next frame while this one is still to be shown: what was
//! gathered waits until the list it belongs to goes to the card ([`ran`]), which the thread that shows frames does. From an earlier fork's `dlssfg.rs`
//! (GPL-3.0-or-later; see NOTICE.md). NVIDIA's generator shows its pictures by our pacer ([`super::dlssg`]); Intel's XeSS is a swap chain of its own that
//! generates and paces them itself ([`super::xefg`], ported from larp); AMD's FSR is either ([`super::fsrfg`], ported from larp): AMD's swap
//! chain where `fsr_fg_swapchain` asks for it, else our pacer. All of it follows the menu while the game runs ([`super::fgswitch`]).
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::*};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

use csr_game::hooks::{Hooks, Viewports};
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::core::Interface;

use super::textures::Tex;
use crate::d3d::err;

/// The most there are to each of the engine's frames (MVFG's five; DLSS's as the driver says, XeSS's [`XESS_MOST`]).
pub(super) const MOST: u32 = super::mvfg::MOST;
/// The most Intel's swap chain is asked for (4x).
const XESS_MOST: u32 = 3;

/// How the interface and our panels are kept out of the pictures made, said once at a generator's start. Our pacer (DLSS, MVFG, FSR on
/// our pacer) makes its pictures of the engine's picture alone and lays the interface and the panels over every one it shows; Intel's
/// swap chain is given a UI texture as well ([`super::xefg::ui_texture`], its own line); AMD's swap chain is given the picture without them.
pub(super) const UI_ON_OUR_PACER: &str = "UI kept out: made of the picture alone, the interface and our panels laid over every picture shown, made or the engine's";
pub(super) const UI_ON_AMD_SWAP_CHAIN: &str = "UI kept out by the HUD-less colour alone (AMD finds the interface where the window's buffer differs from it; what is half see-through moves with the scene; FSR on our pacer lays it over every picture)";

fn held<T>(lock: &'static Mutex<T>) -> MutexGuard<'static, T> {
    lock.lock().unwrap_or_else(|e| e.into_inner())
}

// ---- What is wanted -----------------------------------------------------------------------------------------------------------------------

/// Who makes the pictures.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Generator {
    Dlss,
    /// AMD's FSR frame generation: AMD's swap chain where `fsr_fg_swapchain` asks for it on an AMD card, else our pacer ([`super::fsrfg`]).
    Fsr,
    /// Intel's XeSS frame generation: its swap chain ([`super::xefg`]).
    Xess,
    /// larp's own, from the engine's motion vectors and depth, on any card ([`super::mvfg`]): by our pacer.
    Mvfg,
    /// DittoSR's, FidelityFX's frame generation in DittoSR's library ([`super::fsrfg`] on [`super::fsr::ditto`]): by our pacer.
    Ditto,
}

impl Generator {
    pub(super) fn name(self) -> &'static str {
        match self {
            Generator::Dlss => "DLSS",
            Generator::Fsr => "FSR",
            Generator::Xess => "XeSS",
            Generator::Mvfg => "MVFG",
            Generator::Ditto => "DittoSR",
        }
    }
}

static ASKED: AtomicU32 = AtomicU32::new(0);
/// As the settings have it: 0 not said (DLSS where the card has it, else FSR), 1 DLSS, 2 FSR, 3 XeSS, 4 MVFG, 5 DittoSR.
static WHO: AtomicU32 = AtomicU32::new(0);
/// How many DLSS makes at the most on this card, or why none.
static OFFERED: OnceLock<Result<u32, String>> = OnceLock::new();
/// Why the generator gave up, until the menu asks for something else ([`ask`], [`ask_generator`]).
static GAVE_UP: Mutex<Option<String>> = Mutex::new(None);

/// So many pictures to each of the engine's frames from its next present on (0: none). Live, from the menu: a new choice tries again what gave up,
/// and the receipts begin anew.
pub fn ask(count: u32) {
    let count = count.min(MOST);
    if ASKED.swap(count, Relaxed) != count {
        chosen_anew();
    }
}

pub fn ask_generator(who: Option<u32>) {
    let who = who.unwrap_or(0);
    if WHO.swap(who, Relaxed) != who {
        chosen_anew();
    }
}

/// The menu asks for something else of frame generation.
fn chosen_anew() {
    held(&GAVE_UP).take();
    super::fgskip::switched();
}

fn generator() -> Generator {
    generator_of(WHO.load(Relaxed), OFFERED.get())
}

/// The generator of the settings' number; not said, DLSS where the driver offers it, else FSR (the row's default).
fn generator_of(who: u32, dlss: Option<&Result<u32, String>>) -> Generator {
    match who {
        1 => Generator::Dlss,
        2 => Generator::Fsr,
        3 => Generator::Xess,
        4 => Generator::Mvfg,
        5 => Generator::Ditto,
        _ if matches!(dlss, Some(Ok(1..))) => Generator::Dlss,
        _ => Generator::Fsr,
    }
}

/// What the driver says of DLSS's.
pub(super) fn offered(most: Result<u32, String>) {
    match &most {
        Ok(most) => tracing::info!("frame generation: DLSS makes up to {most} pictures to a frame here"),
        Err(why) => tracing::info!("frame generation: none by DLSS here: {why}"),
    }
    let _ = OFFERED.set(most);
}

/// It failed too often: none until the menu asks for something else.
pub(super) fn give_up(why: String) {
    tracing::warn!("frame generation: given up until another choice in the menu: {why}");
    *held(&GAVE_UP) = Some(why);
}

/// None are made while a cutscene plays, if the player wants that.
static NOT_IN_CUTSCENES: AtomicBool = AtomicBool::new(false);

pub(crate) fn rest_in_cutscenes(on: bool) {
    NOT_IN_CUTSCENES.store(on, Relaxed);
}

/// What the menu's frame generation rows say of what runs now, and what it waits for.
#[derive(Clone, Debug, PartialEq)]
struct Seen {
    asked: (u32, Generator),
    wanted: Result<u32, String>,
    /// The window's buffers are still to be made anew for this owner.
    pending: Option<super::fgswitch::Owner>,
    /// No upscaler of ours makes the engine's picture, and which one the row's press turns on (none: none is to be had).
    needs_upscaler: Option<Option<&'static str>>,
    /// Generated pictures were shown just now.
    running: bool,
    /// Intel's version, and the pictures each frame becomes, while it generates.
    xess: Option<(String, u32)>,
    /// What AMD's swap chain says, while FSR presents there.
    fsr: Option<String>,
}

/// What the row says ([`status`]).
fn say(s: &Seen) -> String {
    // (The menu's language: csr's catalogs, `fg.status.*`.)
    use csr_core::i18n::{format, text};
    let (count, who) = s.asked;
    let n = count.min(MOST) + 1;
    if count == 0 {
        return match s.pending {
            Some(_) => text("fg.status.off_pending").into(),
            None => text("fg.status.off").into(),
        };
    }
    if let Some(fix) = s.needs_upscaler {
        return match fix {
            Some(fix) => format("fg.status.needs_upscaler", &[&who.name(), &n, &fix.to_uppercase()]),
            None => format("fg.status.no_upscaler", &[&who.name(), &n]),
        };
    }
    if let Some(owner) = s.pending {
        return format("fg.status.pending", &[&who.name(), &n, &owner.name()]);
    }
    let made = match &s.wanted {
        Ok(0) => return text("fg.status.cutscene").into(),
        Ok(made) => *made,
        Err(why) => return format("fg.status.none", &[why]),
    };
    let shown = made + 1;
    let most = if made < count { format!(" {}", format("fg.status.most", &[&n, &shown])) } else { String::new() };
    match (who, &s.xess, &s.fsr) {
        (Generator::Xess, Some((version, each)), _) => format("fg.status.running", &[&format!("XeSS {version}"), each, &most]),
        (Generator::Fsr, _, Some(said)) if s.running => format!("{said}{most}"),
        _ if s.running => format("fg.status.running", &[&who.name(), &shown, &most]),
        _ => format("fg.status.waiting", &[&who.name(), &shown, &most]),
    }
}

/// What it does now, for the menu.
pub(crate) fn status() -> String {
    let asked = asked();
    let way = super::fgswitch::way();
    let wanted = wanted();
    let seen = Seen {
        asked,
        pending: way.pending.then_some(way.wanted),
        needs_upscaler: needs_upscaler(asked).then(upscaler_fix),
        running: super::fgskip::generating(Duration::from_secs(1)),
        xess: super::xefg::status().filter(|_| asked.1 == Generator::Xess),
        fsr: super::fsrfg::status().filter(|_| asked.1 == Generator::Fsr && super::fsrfg::presents()),
        wanted,
    };
    say(&seen)
}

/// Frame generation is asked for, and the engine's own upscaler makes its picture: no call of ours gives a frame's inputs.
fn needs_upscaler((count, _): (u32, Generator)) -> bool {
    count > 0 && super::upscaler::who() == super::upscaler::Who::Own
}

/// The upscaler the frame generation rows' press turns on while frame generation needs one ([`needs_upscaler`]): FSR where it is to be had,
/// else DLSS; none: neither, or nothing is needed.
pub(crate) fn upscaler_fix() -> Option<&'static str> {
    if !needs_upscaler(asked()) {
        return None;
    }
    if super::fsr::there() {
        Some("fsr")
    } else if super::dlss::there() {
        Some("dlss")
    } else {
        None
    }
}

pub(crate) use super::fgskip::Figures;

/// Frame generation as it runs now, for the panels (F9): who makes the pictures, which way they are shown ("our pacer", "AMD's swap chain",
/// "Intel's swap chain"), and how many pictures each frame becomes (2 for 2x); none while it makes none.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(dead_code, reason = "read by the panels (F9)")]
pub(crate) struct Running {
    pub(crate) generator: &'static str,
    pub(crate) way: &'static str,
    pub(crate) times: u32,
}

/// [`Running`] and [`Figures`] since frame generation was last switched: the data of larp's frame generation rows and meter, for whoever draws them.
#[allow(dead_code, reason = "the data for the panels' frame generation rows (F9), which the overlay draws")]
pub(crate) fn figures() -> (Option<Running>, Figures) {
    let running = match (asked(), wanted()) {
        ((1.., who), Ok(made @ 1..)) => Some(running_of(who, made, super::fgswitch::now())),
        _ => None,
    };
    (running, super::fgskip::figures())
}

fn running_of(who: Generator, made: u32, owner: super::fgswitch::Owner) -> Running {
    use super::fgswitch::Owner;
    let way = match (who, owner) {
        (Generator::Xess, Owner::Intel) => "Intel's swap chain",
        (Generator::Fsr, Owner::Amd) => "AMD's swap chain",
        _ => "our pacer",
    };
    // (Intel's swap chain says itself what it shows; before it does, what was asked.)
    let times = match who {
        Generator::Xess => super::xefg::status().map_or(made + 1, |(_, each)| each),
        _ => made + 1,
    };
    Running { generator: who.name(), way, times }
}

/// What the player asks for.
pub(super) fn asked() -> (u32, Generator) {
    // csr: none while the player's ReShade runs (LARP_RESHADE).
    (if crate::system::reshade::loaded() { 0 } else { ASKED.load(Relaxed) }, generator())
}

/// How many are made to each frame, or why none.
pub(super) fn wanted() -> Result<u32, String> {
    if let Some(why) = held(&GAVE_UP).clone() {
        return Err(why);
    }
    if ASKED.load(Relaxed) > 0 && crate::system::reshade::loaded() {
        return Err("ReShade runs (LARP_RESHADE=1): frame generation stays off while it does".to_owned());
    }
    if ASKED.load(Relaxed) > 0 && NOT_IN_CUTSCENES.load(Relaxed) && crate::watch::cutscene_plays() {
        return Ok(0);
    }
    let nobody = Err("DLSS does not make the engine's picture as large as the screen, and what is needed of a frame comes from there".to_owned());
    let asked = asked();
    let fsr = if asked.1 == Generator::Ditto { ditto() } else { fsr() };
    allowed_with(asked, OFFERED.get().unwrap_or(&nobody), &xess(), &fsr, super::fgswitch::way())
}

/// What AMD's frame generation makes at the most to each frame in this run (one, 2x), or why it makes none: on AMD's swap chain where it
/// presents, else by our pacer.
fn fsr() -> Result<u32, String> {
    if super::fsrfg::presents() || super::fsrfg::there() {
        Ok(1)
    } else {
        Err("AMD's frame generation is not to be had: amd_fidelityfx_framegeneration_dx12.dll goes beside AMD's loader in the folder fsr".into())
    }
}

/// What DittoSR's frame generation makes at the most to each frame (one, 2x, by our pacer), or why it makes none.
fn ditto() -> Result<u32, String> {
    if super::fsr::ditto_there() {
        Ok(1)
    } else {
        Err("DittoSR's frame generation is not to be had: amd_fidelityfx_dx12.dll goes in the folder dittosr (or LARP_DITTOSR_PATH)".into())
    }
}

/// What Intel's swap chain makes at the most to each frame now, or why it makes none.
fn xess() -> Result<u32, String> {
    if super::xefg::presents() {
        return Ok(super::xefg::most_made());
    }
    Err(match super::xefg::not_used() {
        Some(why) => format!("XeSS: {why}"),
        None if super::xefg::only_at_a_start() => {
            "XeSS: this libxess_fg.dll cannot let go of its swap chain while the game runs, so XeSS chosen now takes effect at the next start".into()
        }
        None => "XeSS: Intel's swap chain is not made".into(),
    })
}

/// `xess`, `fsr`: as [`xess`] and [`fsr`] say (`fsr`: [`ditto`]'s where DittoSR is asked for); `way`: who owns the window's buffers, and whether they are made anew for the choice in a moment.
/// Intel's and AMD's swap chains generate only for their own generator; our pacer only on our buffers.
fn allowed_with(
    (count, who): (u32, Generator),
    offered: &Result<u32, String>,
    xess: &Result<u32, String>,
    fsr: &Result<u32, String>,
    way: super::fgswitch::Way,
) -> Result<u32, String> {
    use super::fgswitch::Owner;
    match who {
        _ if count == 0 => Ok(0),
        _ if way.pending => Err(format!("{} starts once the window's buffers are made anew as {}", who.name(), way.wanted.name())),
        Generator::Xess if way.now == Owner::Intel => xess.clone().map(|most| count.min(most).min(XESS_MOST)),
        Generator::Xess => Err(xess.clone().err().unwrap_or_else(|| "XeSS: Intel's swap chain is not made".into())),
        _ if way.now == Owner::Intel => Err("Intel's swap chain presents, and its library cannot let go of it while the game runs: another generator takes effect at the next start".into()),
        Generator::Fsr => fsr.clone().map(|most| count.min(most)),
        _ if way.now == Owner::Amd => Err("AMD's swap chain presents: another generator starts once the window's buffers are ours again".into()),
        Generator::Ditto => fsr.clone().map(|most| count.min(most)),
        Generator::Dlss => offered.clone().map(|most| count.min(most)),
        Generator::Mvfg => Ok(count.min(super::mvfg::MOST)),
    }
}

/// The multiplier asked of XeSS (2 to 4; 0: XeSS is not the generator, or none is asked for).
pub(super) fn xess_asked() -> u32 {
    match asked() {
        (count @ 1.., Generator::Xess) => count.min(XESS_MOST) + 1,
        _ => 0,
    }
}

/// XeSS is to make pictures now (not while a cutscene rests it, nor once it gave up).
pub(super) fn xess_wanted() -> bool {
    asked().1 == Generator::Xess && matches!(wanted(), Ok(1..))
}

/// DLSS is to make pictures now (not while a cutscene rests it, nor once it gave up).
pub(super) fn dlss_wanted() -> bool {
    asked().1 == Generator::Dlss && matches!(wanted(), Ok(1..))
}

/// FSR is to make pictures now (not while a cutscene rests it, nor once it gave up).
pub(super) fn fsr_wanted() -> bool {
    asked().1 == Generator::Fsr && matches!(wanted(), Ok(1..))
}

/// Our own pacer makes them: the window's buffers are ours (not a generator's swap chain).
pub(super) fn ours() -> bool {
    super::fgswitch::now() == super::fgswitch::Owner::Ours
}

// ---- The camera ---------------------------------------------------------------------------------------------------------------------------

/// The engine's camera: its matrix (rows right, up, back and place), how near and far it sees, the angle from top to bottom in degrees, and width by
/// height.
#[derive(Clone, Copy, Debug)]
struct Camera {
    matrix: [[f32; 4]; 4],
    near: f32,
    far: f32,
    degrees: f32,
    aspect: f32,
}

static VIEWPORTS: OnceLock<(Viewports, usize)> = OnceLock::new();

/// Where the camera is found in this build, whose program is at `base`.
pub(super) fn camera_is(base: usize, hooks: &Hooks) {
    if let Some(viewports) = hooks.viewports {
        let _ = VIEWPORTS.set((viewports, base));
    }
}

/// The camera of the frame this thread of the engine's records: the one its upscaler's description is made of, picked as the engine picks it.
fn camera() -> Option<Camera> {
    let (v, base) = VIEWPORTS.get()?;
    let block = crate::engine::thread_block();
    if block == 0 {
        return None;
    }
    // SAFETY: a thread of the engine's with its block; globals of the program, and a record within their table.
    unsafe {
        let flags = ((block + v.thread_flags) as *const u32).read_unaligned();
        let index = ((base + v.index[usize::from(flags & v.thread_mask != 0)]) as *const i32).read_volatile();
        if !(0..16).contains(&index) {
            return None;
        }
        let record = base + v.table + index as usize * v.record;
        let matrix = ((record + v.camera) as *const [[f32; 4]; 4]).read_volatile();
        let [near, far, degrees, aspect] = ((record + v.perspective) as *const [f32; 4]).read_volatile();
        Some(Camera { matrix, near, far, degrees, aspect })
    }
}

pub(super) type M4 = [[f64; 4]; 4];

fn mul(a: &M4, b: &M4) -> M4 {
    std::array::from_fn(|i| std::array::from_fn(|j| (0..4).map(|k| a[i][k] * b[k][j]).sum()))
}

pub(super) fn single(m: &M4) -> [[f32; 4]; 4] {
    m.map(|row| row.map(|v| v as f32))
}

/// A camera as generators want it. Vectors are rows, and a matrix stands to their right.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct View {
    pub(super) to_world: M4,
    pub(super) from_world: M4,
    /// To where it is on the screen (without the picture's movement by parts of a pixel), and back.
    pub(super) to_clip: M4,
    pub(super) from_clip: M4,
    pub(super) near: f32,
    pub(super) far: f32,
    /// Radians.
    pub(super) fov: f32,
    pub(super) aspect: f32,
}

impl View {
    /// None: that is not the camera the upscaler's description (`planes`, `fov` in radians) was made of.
    fn of(camera: &Camera, planes: [f32; 2], fov: f32, inverted: bool) -> Option<View> {
        let [right, up, back, at] = camera.matrix.map(|row| [0, 1, 2].map(|i| f64::from(row[i])));
        let dot = |a: [f64; 3], b: [f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
        let unit = |a| (dot(a, a) - 1.0).abs() < 0.02;
        let square = |a, b| dot(a, b).abs() < 0.02;
        let axes = unit(right) && unit(up) && unit(back) && square(right, up) && square(up, back) && square(back, right);
        if !axes || !at.iter().all(|v| v.is_finite()) {
            return None;
        }
        let ordered = |a: f32, b: f32| (f64::from(a.min(b)), f64::from(a.max(b)));
        let ((near, far), (least, most)) = (ordered(camera.near, camera.far), ordered(planes[0], planes[1]));
        let (angle, aspect) = (f64::from(camera.degrees).to_radians(), f64::from(camera.aspect));
        let sane = near > 0.0 && far > near && far.is_finite() && angle > 0.01 && angle < 3.1 && aspect > 0.1 && aspect < 10.0;
        let close = |a: f64, b: f64| (a - b).abs() <= 1e-3 * a.abs().max(b.abs());
        if !(sane && close(near, least) && close(far, most) && close(angle, f64::from(fov))) {
            return None;
        }
        let row = |a: [f64; 3], w| [a[0], a[1], a[2], w];
        let to_world = [row(right, 0.0), row(up, 0.0), row(back, 0.0), row(at, 1.0)];
        let column = |i: usize| [right[i], up[i], back[i], 0.0];
        let from_world = [column(0), column(1), column(2), [-dot(at, right), -dot(at, up), -dot(at, back), 1.0]];
        // It looks down its third axis the other way.
        let (sx, sy) = (1.0 / ((angle / 2.0).tan() * aspect), 1.0 / (angle / 2.0).tan());
        let (a, b) = if inverted { (near / (far - near), near * far / (far - near)) } else { (far / (near - far), near * far / (near - far)) };
        let to_clip = [[sx, 0.0, 0.0, 0.0], [0.0, sy, 0.0, 0.0], [0.0, 0.0, a, -1.0], [0.0, 0.0, b, 0.0]];
        let from_clip = [[1.0 / sx, 0.0, 0.0, 0.0], [0.0, 1.0 / sy, 0.0, 0.0], [0.0, 0.0, 0.0, 1.0 / b], [0.0, 0.0, -1.0, a / b]];
        Some(View { to_world, from_world, to_clip, from_clip, near: near as f32, far: far as f32, fov: angle as f32, aspect: aspect as f32 })
    }

    /// From this one's screen to `other`'s.
    pub(super) fn to(&self, other: &View) -> M4 {
        mul(&mul(&mul(&self.from_clip, &self.to_world), &other.from_world), &other.to_clip)
    }

    /// Right, up, forward, and where it is.
    pub(super) fn axes(&self) -> [[f32; 3]; 4] {
        let row = |i: usize, sign: f64| [0, 1, 2].map(|j| (self.to_world[i][j] * sign) as f32);
        [row(0, 1.0), row(1, 1.0), row(2, -1.0), row(3, 1.0)]
    }
}

// ---- What a frame gives --------------------------------------------------------------------------------------------------------------------

/// What the engine says to its upscaler of a frame.
#[derive(Clone, Copy)]
pub(super) struct Said {
    pub(super) render: [u32; 2],
    /// The part of the movements' texture that is used.
    pub(super) vectors_size: [u32; 2],
    pub(super) vectors_scale: [f32; 2],
    /// In pixels as drawn.
    pub(super) jitter: [f32; 2],
    pub(super) reset: bool,
    pub(super) planes: [f32; 2],
    /// Radians.
    pub(super) fov: f32,
    pub(super) inverted: bool,
    pub(super) vectors_jittered: bool,
}

/// Ours of a frame's depth and movements. Whoever names them in a list keeps them until it has run.
pub(super) struct Copies {
    pub(super) depth: ID3D12Resource,
    pub(super) vectors: ID3D12Resource,
    pub(super) of: [(u64, u32, i32); 2],
}

#[cfg(test)]
impl Copies {
    pub(super) fn for_tests(depth: ID3D12Resource, vectors: ID3D12Resource) -> Copies {
        Copies { depth, vectors, of: Default::default() }
    }
}

pub(super) struct Inputs {
    pub(super) copies: Arc<Copies>,
    pub(super) said: Said,
    pub(super) view: Option<View>,
    /// What the engine had taken of the mouse and the stick when its camera was read, for [`super::warp`].
    pub(super) consumed: super::warp::ConsumedInput,
}

/// The most pairs of copies at once ([`COPIES`]).
const COPY_SLOTS: usize = 6;
/// Our pairs of copies, each in a slot of its own. A frame's copies go into a slot nobody else holds ([`copy_slot`]), never into one that a
/// reader of an earlier frame still has (one pair written by every frame was read after the next frame's copy was on its way).
static COPIES: Mutex<Vec<Arc<Copies>>> = Mutex::new(Vec::new());
/// Copies nobody makes any more, which lists on their way may still use.
static LEFT: Mutex<Vec<(Instant, Arc<Copies>)>> = Mutex::new(Vec::new());

/// How a texture lies, for a list of ours. All rest [`Lie::Home`].
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Lie {
    Home,
    CopiedInto,
    Read,
    Written,
}

impl Lie {
    fn api(self) -> (D3D12_BARRIER_SYNC, D3D12_BARRIER_ACCESS, D3D12_BARRIER_LAYOUT) {
        match self {
            Lie::Home => (D3D12_BARRIER_SYNC_ALL, D3D12_BARRIER_ACCESS_COMMON, D3D12_BARRIER_LAYOUT_COMMON),
            Lie::CopiedInto => (D3D12_BARRIER_SYNC_COPY, D3D12_BARRIER_ACCESS_COPY_DEST, D3D12_BARRIER_LAYOUT_COPY_DEST),
            Lie::Read => (D3D12_BARRIER_SYNC_COMPUTE_SHADING, D3D12_BARRIER_ACCESS_SHADER_RESOURCE, D3D12_BARRIER_LAYOUT_SHADER_RESOURCE),
            Lie::Written => (D3D12_BARRIER_SYNC_COMPUTE_SHADING, D3D12_BARRIER_ACCESS_UNORDERED_ACCESS, D3D12_BARRIER_LAYOUT_UNORDERED_ACCESS),
        }
    }
}

/// # Safety
/// An open list; the textures lie as `from` says and live until it has run.
pub(super) unsafe fn turn(list: &ID3D12GraphicsCommandList7, textures: &[&ID3D12Resource], from: Lie, to: Lie) {
    let ((sync, access, layout), (next, wants, then)) = (from.api(), to.api());
    let one = |texture: &&ID3D12Resource| D3D12_TEXTURE_BARRIER {
        SyncBefore: sync,
        SyncAfter: next,
        AccessBefore: access,
        AccessAfter: wants,
        LayoutBefore: layout,
        LayoutAfter: then,
        // SAFETY: a borrowed pointer the barrier never releases.
        pResource: unsafe { std::mem::transmute_copy(*texture) },
        Subresources: D3D12_BARRIER_SUBRESOURCE_RANGE { IndexOrFirstMipLevel: u32::MAX, ..Default::default() },
        Flags: D3D12_TEXTURE_BARRIER_FLAG_NONE,
    };
    let all: Vec<_> = textures.iter().map(one).collect();
    if all.is_empty() {
        return;
    }
    let group = D3D12_BARRIER_GROUP { Type: D3D12_BARRIER_TYPE_TEXTURE, NumBarriers: all.len() as u32, Anonymous: D3D12_BARRIER_GROUP_0 { pTextureBarriers: all.as_ptr() } };
    // SAFETY: the caller's.
    unsafe { list.Barrier(&[group]) };
}

/// A texture of ours, at home.
pub(super) fn texture(device: &ID3D12Device, desc: &D3D12_RESOURCE_DESC1) -> Result<ID3D12Resource, String> {
    let device: ID3D12Device10 = device.cast().map_err(err("a device that knows layouts"))?;
    let heap = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() };
    let mut made = None;
    // SAFETY: a plain creation; the descriptions live for the call.
    unsafe { device.CreateCommittedResource3(&heap, D3D12_HEAP_FLAG_NONE, desc, D3D12_BARRIER_LAYOUT_COMMON, None, None, None, &mut made) }
        .map_err(err("a texture of ours"))?;
    made.ok_or_else(|| "no texture".into())
}

/// What a picture of ours is like.
pub(super) fn plain([width, height]: [u32; 2], format: DXGI_FORMAT, flags: D3D12_RESOURCE_FLAGS) -> D3D12_RESOURCE_DESC1 {
    D3D12_RESOURCE_DESC1 {
        Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
        Width: width.into(),
        Height: height,
        DepthOrArraySize: 1,
        MipLevels: 1,
        Format: format,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Flags: flags,
        ..Default::default()
    }
}

/// Which slot a frame's copies go to ([`copy_slot`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CopySlot {
    /// A free one made for the same sizes and formats: written again.
    Reuse(usize),
    /// A free one made for others: made again in its place.
    Replace(usize),
    /// None free, and fewer than [`COPY_SLOTS`]: one more.
    New,
}

/// Of the slots `pool`, where the next copies go: a free one that `fits`, else a free one, else a new one while there are fewer than
/// [`COPY_SLOTS`]; none when every slot is held (the frame then has none). Free: held by the pool alone.
fn copy_slot<T>(pool: &[Arc<T>], fits: impl Fn(&T) -> bool) -> Option<CopySlot> {
    let mut idle = None;
    for (index, copies) in pool.iter().enumerate() {
        if Arc::strong_count(copies) == 1 {
            if fits(copies) {
                return Some(CopySlot::Reuse(index));
            }
            idle = Some(index);
        }
    }
    idle.map(CopySlot::Replace).or_else(|| (pool.len() < COPY_SLOTS).then_some(CopySlot::New))
}

/// Copies to be written for this frame; none while every slot is held by a reader.
fn copies(device: &ID3D12Device, depth: &ID3D12Resource, vectors: &ID3D12Resource) -> Result<Option<Arc<Copies>>, String> {
    // SAFETY: plain questions about live textures.
    let descs = [depth, vectors].map(|t| unsafe { t.GetDesc() });
    let of = descs.map(|d| (d.Width, d.Height, d.Format.0));
    let mut pool = held(&COPIES);
    let slot = match copy_slot(&pool, |c| c.of == of) {
        Some(CopySlot::Reuse(i)) => return Ok(Some(pool[i].clone())),
        Some(slot) => slot,
        None => {
            super::fgskip::no_slot();
            return Ok(None);
        }
    };
    let like = |d: &D3D12_RESOURCE_DESC| D3D12_RESOURCE_DESC1 {
        DepthOrArraySize: d.DepthOrArraySize,
        MipLevels: d.MipLevels,
        ..plain([d.Width as u32, d.Height], d.Format, d.Flags & D3D12_RESOURCE_FLAG_ALLOW_DEPTH_STENCIL)
    };
    let made = Arc::new(Copies { depth: texture(device, &like(&descs[0]))?, vectors: texture(device, &like(&descs[1]))?, of });
    match slot {
        CopySlot::Replace(i) => {
            // (A list on its way may still write the old ones.)
            held(&LEFT).push((Instant::now(), std::mem::replace(&mut pool[i], made.clone())));
        }
        _ => {
            pool.push(made.clone());
            tracing::info!("copies of a frame's depth and movement (width, height, format): {of:?}, {} of them now", pool.len());
        }
    }
    Ok(Some(made))
}

/// Copies the frame's depth and movements behind what is in `list`, which is open; none while every slot of copies is held by a reader.
pub(super) fn copy(list: &ID3D12GraphicsCommandList7, depth: &Tex, vectors: &Tex) -> Result<Option<Arc<Copies>>, String> {
    let mut device: Option<ID3D12Device> = None;
    // SAFETY: a plain question.
    unsafe { depth.resource.GetDevice(&mut device) }.map_err(err("the card of a texture"))?;
    let Some(copies) = copies(&device.ok_or("a texture without a card")?, &depth.resource, &vectors.resource)? else { return Ok(None) };
    let ours = [&copies.depth, &copies.vectors];
    // SAFETY: an open list; the engine's two textures are at home, where copies read them, and kept with it; ours are kept long enough ([`LEFT`]).
    unsafe {
        turn(list, &ours, Lie::Home, Lie::CopiedInto);
        list.CopyResource(&copies.depth, &depth.resource);
        list.CopyResource(&copies.vectors, &vectors.resource);
        turn(list, &ours, Lie::CopiedInto, Lie::Home);
    }
    Ok(Some(copies))
}

/// The upscaler's work is in `list`, which is open: the frame's depth and movements are copied behind it. Nothing, if nobody wants them.
/// [`recorded`] has to follow.
pub(super) fn copied(list: &ID3D12GraphicsCommandList7, depth: &Tex, vectors: &Tex, said: Said) -> Option<Inputs> {
    if !matches!(wanted(), Ok(1..)) && !super::warp::wanted() {
        return None;
    }
    let copies = match copy(list, depth, vectors) {
        Ok(Some(copies)) => copies,
        Ok(None) => return None,
        Err(why) => {
            give_up(why);
            return None;
        }
    };
    let camera = camera();
    let view = camera.as_ref().and_then(|c| View::of(c, said.planes, said.fov, said.inverted));
    static SAID: AtomicBool = AtomicBool::new(false);
    if view.is_none() && !SAID.swap(true, Relaxed) {
        tracing::warn!("frame generation: a frame without: the camera is not the one of the upscaler: {camera:?}, planes {:?}, angle {}", said.planes, said.fov);
    }
    let consumed = super::warp::seen(view.filter(|_| !said.reset));
    // (The generators' reset, guarded if asked: [`super::fg_reset`]. The upscaler was told the title's.)
    let said = Said { reset: super::fg_reset::reset(said.reset, view.as_ref()), ..said };
    Some(Inputs { copies, said, view, consumed })
}

/// What was gathered, on its way to a present.
struct Way {
    /// By the number of the list it was recorded in.
    pending: Vec<(u64, Inputs)>,
    /// Its list went to the card, and no present took it yet.
    ran: Option<Inputs>,
}

static WAY: Mutex<Way> = Mutex::new(Way { pending: Vec::new(), ran: None });
static ANY: AtomicBool = AtomicBool::new(false);

impl Way {
    fn recorded(&mut self, list: u64, inputs: Inputs) {
        super::fgskip::recorded();
        // (Lists that never go to the card leave theirs here.)
        if self.pending.len() >= 8 {
            self.pending.remove(0);
        }
        self.pending.push((list, inputs));
    }

    /// Whether the list had something.
    fn ran(&mut self, list: u64) -> bool {
        let Some(i) = self.pending.iter().position(|&(of, _)| of == list) else { return false };
        let mut inputs = self.pending.remove(i).1;
        super::fgskip::ran(self.ran.is_some());
        // (Nobody showed the one before: that the picture has nothing before it still counts.)
        inputs.said.reset |= self.ran.as_ref().is_some_and(|before| before.said.reset);
        self.ran = Some(inputs);
        true
    }
}

/// They were recorded in the list of this number.
pub(super) fn recorded(list: u64, inputs: Inputs) {
    held(&WAY).recorded(list, inputs);
    ANY.store(true, Release);
}

/// The list of this number goes to the card, on the graphics queue.
#[cfg(test)]
pub(super) fn ran(list: u64) {
    ran_on(list, 0);
}

/// The list of this number goes to the card, on the engine's queue `queue` (0: graphics, where the present is).
#[inline]
pub(super) fn ran_on(list: u64, queue: usize) {
    if ANY.load(Acquire) {
        let mut way = held(&WAY);
        if way.ran(list) {
            super::fgskip::queue(queue);
        }
        ANY.store(!way.pending.is_empty(), Release);
    }
}

/// What the frame that is shown now is made of; none: nothing was made as large as the screen for it (a menu, a film, a load), or frame
/// generation is held back while the world starts to draw ([`start_held`]).
pub(super) fn take() -> Option<Inputs> {
    let mut way = held(&WAY);
    let taken = way.ran.take();
    super::fgskip::taken(taken.is_some(), !way.pending.is_empty());
    drop(way);
    if !matches!(wanted(), Ok(1..)) {
        start_hold_off();
        return taken;
    }
    if start_held(taken.is_some()) {
        super::fgskip::held();
        return None;
    }
    let mut taken = taken;
    if let Some(inputs) = taken.as_mut()
        && let Some(gap) = held(&GAP).step(Instant::now())
    {
        // A hitch, a menu or a load since the last frame with inputs: the generators' history starts anew, as at the engine's own reset.
        inputs.said.reset = true;
        static SAID: AtomicU32 = AtomicU32::new(0);
        if SAID.fetch_add(1, Relaxed) < 8 {
            tracing::info!(
                gap_ms = gap.as_millis() as u64,
                "frame generation: history starts anew after a hitch, menu or load between frames with inputs (said 8 times at most)"
            );
        }
    }
    taken
}

// ---- A gap between frames ------------------------------------------------------------------------------------------------------------------

/// The shortest gap between the engine's frames ([`is_gap`]).
const GAP_FLOOR: Duration = Duration::from_millis(100);

/// Whether `step` between two of the engine's frames with inputs is a gap (a hitch, a menu, a load): over 100 ms and over three times the
/// `usual` frame time (none: not known yet). After one the generators' history starts anew. The rule of larp-more-better v0.8.0 (b72e757,
/// `crates/larp-gpu/src/dlssfg.rs` `history_gap`, REA, GPL-3.0-or-later), by way of larp (591f32a8b6).
fn is_gap(step: Duration, usual: Option<Duration>) -> bool {
    step > GAP_FLOOR.max(usual.map_or(Duration::ZERO, |u| u.saturating_mul(3)))
}

/// The engine's frames with inputs, as frame generation is given them: when the last one came, and the usual time between them (seven
/// eighths of the one before and an eighth of the step, gaps left out). larp-more-better v0.8.0 (`history_gap`, `inputs_gap`).
#[derive(Clone, Copy, Debug, Default)]
struct GapClock {
    last: Option<Instant>,
    usual: Option<Duration>,
}

impl GapClock {
    const NEW: GapClock = GapClock { last: None, usual: None };

    /// A frame with inputs at `now`: the gap since the one before, if it was one ([`is_gap`]).
    fn step(&mut self, now: Instant) -> Option<Duration> {
        let before = self.last.replace(now)?;
        let step = now.saturating_duration_since(before);
        if is_gap(step, self.usual) {
            return Some(step);
        }
        self.usual = Some(self.usual.map_or(step, |usual| (usual * 7 + step) / 8));
        None
    }
}

static GAP: Mutex<GapClock> = Mutex::new(GapClock::NEW);

// ---- Held back at the start of the world --------------------------------------------------------------------------------------------------

/// Frames without inputs (a menu, a load) after which the next frames with inputs are held back again.
const HOLD_GAP: u64 = 30;

/// How many frames with inputs are still held back, and how many without came before.
struct Hold {
    gap: u64,
    left: u64,
}

impl Hold {
    /// Before the first frame: as after a long stretch without inputs.
    const START: Hold = Hold { gap: HOLD_GAP + 1, left: 0 };

    /// One frame, with inputs or not: whether it is held back. A frame with inputs after more than [`HOLD_GAP`] without begins a hold of
    /// `frames` frames with inputs.
    fn step(&mut self, inputs: bool, frames: u64) -> bool {
        if !inputs {
            self.gap = self.gap.saturating_add(1);
            return false;
        }
        if self.gap > HOLD_GAP {
            self.left = frames;
        }
        self.gap = 0;
        if self.left == 0 {
            return false;
        }
        self.left -= 1;
        true
    }

    /// A frame shown with frame generation off: no hold runs on, and none begins when it is turned on in the world (only after a new
    /// stretch without inputs).
    fn off(&mut self) {
        *self = Hold { gap: 0, left: 0 };
    }
}

static HOLD: Mutex<Hold> = Mutex::new(Hold::START);

/// `LARP_FSR_FG_HOLD_FRAMES`: so many frames, `0` none; anything else (or nothing) is 120 on AMD RX 7000 and 9000 cards (`newer_amd`), none
/// elsewhere (RX 6000 runs as before).
fn hold_frames(asked: Option<&str>, newer_amd: bool) -> u64 {
    asked.and_then(|v| v.trim().parse().ok()).unwrap_or(if newer_amd { 120 } else { 0 })
}

fn start_hold_frames() -> u64 {
    static FRAMES: OnceLock<u64> = OnceLock::new();
    *FRAMES.get_or_init(|| {
        let newer_amd = matches!(super::card::arch(), super::card::Arch::Rdna3 | super::card::Arch::Rdna4);
        hold_frames(std::env::var("LARP_FSR_FG_HOLD_FRAMES").ok().as_deref(), newer_amd)
    })
}

fn start_hold_off() {
    if start_hold_frames() > 0 {
        held(&HOLD).off();
    }
}

/// Whether frame generation stands aside on this frame (`inputs`: it has the upscaler's inputs) because the world has only just begun to
/// draw: the first frames with inputs after the start or a load. On an RX 9070 XT the device hung within ~40 ms of the first world frame with
/// FSR frame generation on from the start: its context was made inside that frame's long stall, where the first ray tracing structures are
/// built and traced; turned on later, the same ran well (vodka #2775, #2977). Nothing is generated meanwhile, and nothing else changes: the
/// engine's own pictures are shown as they are.
fn start_held(inputs: bool) -> bool {
    let frames = start_hold_frames();
    if frames == 0 {
        return false;
    }
    let mut hold = held(&HOLD);
    let was = hold.left;
    let now = hold.step(inputs, frames);
    if now && was == 0 {
        tracing::info!("frame generation: held back for the first {frames} frames of the world after the start or a load (RX 7000 and 9000; LARP_FSR_FG_HOLD_FRAMES=0 turns this off)");
    }
    now
}

/// Copies left long ago go. (Once a frame.)
pub(super) fn sweep() {
    held(&LEFT).retain(|(since, _)| since.elapsed() < Duration::from_secs(5));
}

/// Nobody wants any more pictures.
pub(super) fn let_go() {
    let mut way = held(&WAY);
    way.pending.clear();
    way.ran = None;
    drop(way);
    copies_go();
}

/// Nobody wants the copies; who still does has them made anew.
pub(super) fn copies_go() {
    let all = std::mem::take(&mut *held(&COPIES));
    held(&LEFT).extend(all.into_iter().map(|old| (Instant::now(), old)));
}

// ---- When each is shown --------------------------------------------------------------------------------------------------------------------

/// One of a frame's pictures.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum One {
    Generated(usize),
    /// The engine's own.
    Real,
}

/// The pictures of a frame that wait for their time. The first generated one is shown at once; the others and the engine's own follow at even steps.
#[derive(Default)]
pub(super) struct Pace {
    waiting: VecDeque<(Instant, One)>,
    last: Option<Instant>,
    /// How long a frame takes lately.
    every: Duration,
    /// Until the card has made the first one the steps do not begin: the present's signal, and when it was sent.
    first: Option<(u64, Instant)>,
}

impl Pace {
    /// The engine shows a frame.
    pub(super) fn frame(&mut self, now: Instant) {
        if let Some(last) = self.last.replace(now) {
            // (Neither a hitch nor two frames at once say how long the next takes.)
            let took = now.saturating_duration_since(last).clamp(Duration::from_millis(4), Duration::from_millis(160));
            self.every = if self.every.is_zero() { took } else { (self.every + took) / 2 };
        }
    }

    /// The first of `each` pictures is on its way with signal `n`; the others wait.
    pub(super) fn plan(&mut self, now: Instant, each: u32, n: u64) {
        let step = self.every / (each + 1);
        self.waiting = (1..each).map(|k| (now + step * k, One::Generated(k as usize))).chain([(now + step * each, One::Real)]).collect();
        self.first = Some((n, now));
    }

    /// The card has come to `done`: as soon as the first is made, or it is late, the others are put off by so long. False: it has to be asked again.
    pub(super) fn begins(&mut self, done: u64, now: Instant) -> bool {
        let Some((n, since)) = self.first else { return true };
        // (The engine's own stays ahead of its next frame.)
        let step = self.every / (self.waiting.len() as u32 + 1);
        let most = step.saturating_sub((step / 4).min(Duration::from_millis(1)));
        let took = now.saturating_duration_since(since);
        if done < n && took < most {
            return false;
        }
        self.waiting.iter_mut().for_each(|(at, _)| *at += took.min(most));
        self.first = None;
        true
    }

    pub(super) fn next(&self) -> Option<Instant> {
        self.waiting.front().map(|&(at, _)| at)
    }

    /// The one whose time has come. Generated ones that the next has overtaken are left out, the engine's own never.
    pub(super) fn due(&mut self, now: Instant) -> Option<One> {
        while let Some(&(at, one)) = self.waiting.front().filter(|&&(at, _)| at <= now) {
            debug_assert!(at <= now);
            self.waiting.pop_front();
            if one == One::Real || self.next().is_none_or(|next| next > now) {
                return Some(one);
            }
            // (Made, and never shown: the next was due already.)
            super::fgskip::dropped(1);
        }
        None
    }

    /// The next frame is here, or the window changes: whether the engine's own picture was still to be shown.
    pub(super) fn over(&mut self) -> bool {
        self.first = None;
        let left = std::mem::take(&mut self.waiting);
        // (Generated ones that wait still are never shown: the next frame is here.)
        super::fgskip::dropped(left.iter().filter(|&&(_, one)| one != One::Real).count() as u64);
        left.iter().any(|&(_, one)| one == One::Real)
    }
}

#[cfg(test)]
#[path = "generate_tests.rs"]
pub(super) mod tests;
