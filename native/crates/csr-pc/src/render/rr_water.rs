//! The water's surface in DLSS Ray Reconstruction's guides (`LARP_RR_WATER=1`, off by default; NVIDIA, with Ray Reconstruction).
//!
//! The engine draws water after its G-buffer, so without this a pixel of water has the ground below it in the guides ([`super::rr`]), or nothing,
//! and keeps the noise of its reflections. Its water ray prepass reads the water's surface (its normal packed as the G-buffer's, its roughness)
//! and depth. Those are read right behind that dispatch, in a list of ours beside it ([`Recorder::keep_water`]): later in the frame their memory
//! may be another texture's. What it read is kept in two textures of ours, for one picture:
//!
//! * Each prepass takes a turn, which the copy writes beside the water. A picture takes the newest turn, once, and its pass leaves water of any
//!   other. So lists that run in another order than they were recorded in, or a frame that had no prepass, show no water, never old water.
//! * Only the size of the view Ray Reconstruction last had is kept, and none of a frame where two views of that size have water.
//! * The engine prepares water at most once a frame, and only with water in view.
//!
//! After vodka v0.9.2 `crates/larp-gpu/src/rr/water.rs` (`LARP_RR_WATER`; its prepass hashes and table places, `draw.rs` `rr_water_bound`),
//! GPL-3.0-or-later; the idea is larp-more-better's water guide. vodka has it on with Ray Reconstruction; here it is asked for, as it has not been
//! seen on a card yet. The prepass's table places are vodka's (words 72 and 24 of the table in slot 1), in entries of eight words.
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;

use super::engine::Pipe;
use super::passes::{Is, Pass, texture, turn};
use super::recorder::Recorder;
use super::records::Says;
use super::textures::Tex;

/// `LARP_RR_WATER=1`. Read once.
pub(super) fn asked() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| super::screen::on("LARP_RR_WATER"))
}

/// The engine's water ray prepass, without and with screen-space hits.
const PREPASS: [u64; 2] = [0x0494_59e0_c78e_0d50, 0x1127_6d0c_8bbe_180a];
/// Where it reads the water's surface and depth: slot and entry.
const SURFACE_AT: (u8, u32) = (1, 72 / 8);
const DEPTH_AT: (u8, u32) = (1, 24 / 8);

/// How the kept water is kept.
pub(super) const SURFACE: DXGI_FORMAT = DXGI_FORMAT_R8G8B8A8_UNORM;
pub(super) const DEPTH: DXGI_FORMAT = DXGI_FORMAT_R32_FLOAT;
/// The turns the passes tell apart: the two bits of alpha the roughness leaves.
const TURNS: u32 = 4;

/// What was told so many frames ago still counts, as in [`super::rr`].
const FRESH: u64 = 12;

/// The view the last picture was for, and which prepass left water for it.
#[derive(Default)]
struct Turns {
    view: Option<([u32; 2], u64)>,
    turn: u32,
    /// The turn and its frame.
    left: Option<(u32, u64)>,
    /// The frame in which a second prepass came before the first was taken.
    twice: Option<u64>,
}

impl Turns {
    /// Whether water of `size` in frame `now` is for a view Ray Reconstruction has.
    fn wanted(&self, size: [u32; 2], now: u64) -> bool {
        self.view.is_some_and(|(view, frame)| view == size && now.saturating_sub(frame) <= FRESH)
    }

    /// The turn a prepass in frame `now` keeps its water in; none where another of this frame did already.
    fn next(&mut self, now: u64) -> Option<u32> {
        if self.left.is_some_and(|(_, frame)| frame == now) {
            self.left = None;
            self.twice = Some(now);
        }
        (self.twice != Some(now)).then(|| {
            self.turn = (self.turn + 1) % TURNS;
            self.turn
        })
    }

    /// A picture of a view of `size` in frame `now`: the turn it is to show, and its frame. Whether or not it shows it, no later one does.
    fn take(&mut self, size: [u32; 2], now: u64) -> Option<(u32, u64)> {
        let same = self.view.replace((size, now)).is_some_and(|(view, _)| view == size);
        self.left.take().filter(|_| same)
    }
}

/// Ours, of the view's size, at home.
struct Kept {
    size: [u32; 2],
    surface: ID3D12Resource,
    depth: ID3D12Resource,
}

#[derive(Default)]
struct Water {
    turns: Turns,
    kept: Option<Kept>,
    /// Those that lists on their way may still use.
    left: Vec<(Instant, Kept)>,
    keep: Option<Pass>,
    lay: Option<Pass>,
}

// SAFETY: D3D12's objects are free-threaded.
unsafe impl Send for Water {}

static WATER: Mutex<Option<Water>> = Mutex::new(None);

fn water() -> MutexGuard<'static, Option<Water>> {
    WATER.lock().unwrap_or_else(|e| e.into_inner())
}

pub(super) fn said_once(why: &str) {
    static SAID: AtomicBool = AtomicBool::new(false);
    if !SAID.swap(true, Relaxed) {
        tracing::info!("Ray Reconstruction: the water is left out of the guides: {why} (said once)");
    }
}

fn size(tex: &Tex) -> [u32; 2] {
    [tex.title.width as u32, tex.title.height]
}

/// The formats a pass reads the prepass's surface and depth in, if it can: both of one size, the surface packed colours, the depth one number
/// a texel. `None`: not these.
fn readable(surface: (u32, [u32; 2]), depth: (u32, [u32; 2], Option<u32>)) -> Option<[DXGI_FORMAT; 2]> {
    let known = matches!(surface.0, 27 | 28);
    let depth_view = match depth.2 {
        Some(view @ (21 | 41)) => view,
        Some(_) => return None,
        None if matches!(depth.0, 39 | 41) => 41,
        None => return None,
    };
    (known && surface.1 == depth.1).then_some([SURFACE, DXGI_FORMAT(depth_view as i32)])
}

impl Recorder {
    /// The last dispatch may be the engine's water ray prepass: what it read is kept for the next picture of Ray Reconstruction's, in a list of
    /// ours beside it.
    ///
    /// # Safety
    /// As [`Recorder::dispatch`], right behind it, with nothing of its own list left to record.
    pub(super) unsafe fn keep_water(&mut self, pipe: Pipe) {
        let [Some(compute), ..] = self.hashes() else { return };
        if !PREPASS.contains(&compute) {
            return;
        }
        // (Our pass reads what it wrote on the graphics queue: another queue's write could meet it.)
        if pipe != Pipe::Compute {
            return said_once("its rays are prepared on the compute queue");
        }
        let r = self.shared();
        // SAFETY: the caller's.
        let mut seen = |(slot, entry): (u8, u32)| match unsafe { self.says(pipe, slot, entry) } {
            Some(Says::Shader { resource, .. }) => r.textures.get(resource.object),
            _ => None,
        };
        let (Some(surface), Some(depth)) = (seen(SURFACE_AT), seen(DEPTH_AT)) else {
            return said_once("one of the prepass's textures is no texture of the engine's");
        };
        let depth_view = depth.depth().then(|| depth.view_format(0, false, 0)).flatten();
        let Some(views) = readable((surface.format, size(&surface)), (depth.format, size(&depth), depth_view)) else {
            return said_once(&format!("its surface is {:?} format {}, its depth {:?} format {}", size(&surface), surface.format, size(&depth), depth.format));
        };
        let at = size(&surface);
        let now = r.space.frames();
        let mut all = water();
        let all = all.get_or_insert_default();
        if !all.turns.wanted(at, now) {
            return;
        }
        let Some(this) = all.turns.next(now) else { return said_once("two views of its size have water in one frame") };
        all.left.retain(|(since, _)| since.elapsed() < Duration::from_secs(5));
        if all.kept.as_ref().is_some_and(|k| k.size != at) {
            all.left.extend(all.kept.take().map(|k| (Instant::now(), k)));
        }
        if all.kept.is_none() {
            match (texture(&r.device, at, SURFACE), texture(&r.device, at, DEPTH)) {
                (Ok(surface), Ok(depth)) => {
                    tracing::info!("Ray Reconstruction: the water's surface joins the guides ({}x{})", at[0], at[1]);
                    all.kept = Some(Kept { size: at, surface, depth });
                }
                (Err(e), _) | (_, Err(e)) => return said_once(&format!("no texture to keep it in: {e}")),
            }
        }
        if all.keep.is_none() {
            match Pass::new(&r.device, KEEP, 3, 2, 2) {
                Ok(pass) => all.keep = Some(pass),
                Err(e) => return said_once(&e),
            }
        }
        let (Some(pass), Some(kept)) = (&mut all.keep, &all.kept) else { return };
        let reads = [Some((&surface.resource, views[0])), Some((&depth.resource, views[1]))];
        let writes = [(&kept.surface, SURFACE), (&kept.depth, DEPTH)];
        // SAFETY: the caller's; its list is ended first.
        let recorded = unsafe {
            self.aside(&[surface.clone(), depth.clone()], |list| {
                writes.iter().for_each(|w| turn(list, w.0, Is::Home, Is::Written));
                pass.run(&r.device, list, &[at[0], at[1], this], &reads, &writes, at.map(|s| s.div_ceil(8)));
                writes.iter().for_each(|w| turn(list, w.0, Is::Written, Is::Home));
            })
        };
        if recorded {
            all.turns.left = Some((this, now));
        }
    }
}

/// The newest water of a view, for the one picture that asks.
pub(super) struct Taken {
    surface: ID3D12Resource,
    depth: ID3D12Resource,
    pub(super) turn: u32,
}

impl Taken {
    /// The kept surface and depth, as passes read them.
    pub(super) fn reads(&self) -> [(&ID3D12Resource, DXGI_FORMAT); 2] {
        [(&self.surface, SURFACE), (&self.depth, DEPTH)]
    }
}

/// To be asked by every picture of `size` Ray Reconstruction is wished for at frame `now`, before it can fail: water one leaves is not the
/// next one's. None: there is none of this frame's.
pub(super) fn take(size: [u32; 2], now: u64) -> Option<Taken> {
    let mut all = water();
    let all = all.get_or_insert_default();
    let (turn, _) = all.turns.take(size, now)?;
    let kept = all.kept.as_ref().filter(|k| k.size == size)?;
    Some(Taken { surface: kept.surface.clone(), depth: kept.depth.clone(), turn })
}

const KEEP: &[u8] = include_bytes!("../../shaders/rr_water_keep.dxil");
const LAY: &[u8] = include_bytes!("../../shaders/rr_water_lay.dxil");
/// The guides' words ([`super::rr`]) as far as the camera, and the turn in the place of whether mirrored light is known.
pub(super) const LAY_WORDS: usize = 16;

/// Records the kept water laid over the guides, which are being written (`Is::Written`), and stay so. `words`: the guides' first ones, with the
/// turn in the last; `depth`: the picture's, as the guides read it.
pub(super) fn lay(device: &ID3D12Device, list: &ID3D12GraphicsCommandList7, taken: &Taken, words: &[u32; LAY_WORDS], depth: (&ID3D12Resource, DXGI_FORMAT), guides: [(&ID3D12Resource, DXGI_FORMAT); 4], render: [u32; 2]) -> Result<(), String> {
    let mut all = water();
    let all = all.get_or_insert_default();
    if all.lay.is_none() {
        all.lay = Some(Pass::new(device, LAY, LAY_WORDS as u32, 3, 4)?);
    }
    let Some(pass) = &mut all.lay else { return Err("no pass for the water".into()) };
    let [surface, water_depth] = taken.reads();
    // (The guides' own pass wrote them just now.)
    guides.iter().for_each(|g| turn(list, g.0, Is::Written, Is::Written));
    pass.run(device, list, words, &[Some(surface), Some(water_depth), Some(depth)], &guides, render.map(|s| s.div_ceil(8)));
    Ok(())
}

/// The guides' words for the water: the camera's, the turn in the place of whether mirrored light is known.
pub(super) fn lay_words(guides: &[u32], turn: u32) -> [u32; LAY_WORDS] {
    let mut w = [0; LAY_WORDS];
    w.copy_from_slice(&guides[..LAY_WORDS]);
    w[15] = turn;
    w
}

#[cfg(test)]
#[path = "rr_water_tests.rs"]
mod tests;
