//! The engine's transparency mask (car glass, windows) in DLSS Ray Reconstruction's bias mask (`LARP_DLSS_MASK_COMBINE=1`, off by default;
//! NVIDIA, with Ray Reconstruction and the engine's masks, `LARP_UPSCALER_MASKS=1`).
//!
//! DLSS gets the engine's reactive mask as its bias input and its transparency mask as the SDK's (`dlss.rs`). Ray Reconstruction reads the
//! former and not the latter: what is behind glass then keeps the history of what the glass mirrored, red and salmon blotches on cars. With this
//! Ray Reconstruction's bias input is the larger of the two at each pixel, made in a texture of ours ([`combined`]); Super Resolution keeps
//! the masks as they are. Where the engine has a reactive mask that cannot be read so, or no transparency mask, nothing changes.
//!
//! After vodka v0.9.2 (`crates/larp-gpu/src/dlss.rs` `combine_rr_masks`, `rr_mask_pair`, `rr_mask_format`; `rr/convert.rs`), #4265 by
//! Finesse9x after tequila 531b151, GPL-3.0-or-later. vodka has it on with the engine's masks; here it is asked for, as it has not been seen on
//! a card yet.
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;

use super::passes::{Is, Pass, texture, turn};
use super::textures::Tex;

/// `LARP_DLSS_MASK_COMBINE=1`. Read once.
pub(super) fn asked() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| super::screen::on("LARP_DLSS_MASK_COMBINE"))
}

/// The format a pass reads a mask of the engine's in (`format`, `size`) for a picture of `render`; none: it cannot.
pub(super) fn mask_view(format: u32, size: [u32; 2], render: [u32; 2]) -> Option<DXGI_FORMAT> {
    if size[0] < render[0] || size[1] < render[1] {
        return None;
    }
    Some(match format {
        60 | 61 => DXGI_FORMAT_R8_UNORM,
        56 => DXGI_FORMAT_R16_UNORM,
        54 => DXGI_FORMAT_R16_FLOAT,
        41 => DXGI_FORMAT_R32_FLOAT,
        _ => return None,
    })
}

/// The same of a texture of the engine's.
pub(super) fn view_of(tex: &Tex, render: [u32; 2]) -> Option<DXGI_FORMAT> {
    if tex.title.dimension != 3 || tex.title.depth > 1 || tex.title.samples > 1 {
        return None;
    }
    mask_view(tex.format, [tex.title.width as u32, tex.title.height], render)
}

/// What is combined: the reactive mask (none: the engine has none) and the transparency mask, as they are read; none: nothing is, where the
/// transparency mask is not there or not readable, or the engine has a reactive mask that is not readable (it is not to be lost).
pub(super) fn pair<T>(reactive: Option<Option<T>>, glass: Option<Option<T>>) -> Option<(Option<T>, T)> {
    let glass = glass??;
    let reactive = match reactive {
        Some(view) => Some(view?),
        None => None,
    };
    Some((reactive, glass))
}

/// Ray Reconstruction's bias input for a picture of `render`, of the engine's `masks` (reactive, transparency) if it is asked for and they can
/// be read; none: the masks as they are.
pub(super) fn for_rays(device: &ID3D12Device, list: &ID3D12GraphicsCommandList7, masks: &[Option<Arc<Tex>>; 2], render: [u32; 2]) -> Option<ID3D12Resource> {
    if !asked() {
        return None;
    }
    fn view(t: &Option<Arc<Tex>>, render: [u32; 2]) -> Option<Option<(&ID3D12Resource, DXGI_FORMAT)>> {
        t.as_ref().map(|t| view_of(t, render).map(|f| (&t.resource, f)))
    }
    let Some((reactive, glass)) = pair(view(&masks[0], render), view(&masks[1], render)) else {
        said_once("the engine's transparency mask is not there or cannot be read (LARP_UPSCALER_MASKS=1 has the engine make it)");
        return None;
    };
    combined(device, list, reactive, glass, render).inspect_err(|why| said_once(why)).ok()
}

fn said_once(why: &str) {
    static SAID: AtomicBool = AtomicBool::new(false);
    if !SAID.swap(true, Relaxed) {
        tracing::info!("Ray Reconstruction: no glass in its bias mask: {why} (said once)");
    }
}

const PROGRAM: &[u8] = include_bytes!("../../shaders/rr_glass.dxil");
const FORMAT: DXGI_FORMAT = DXGI_FORMAT_R8_UNORM;

#[derive(Default)]
struct Made {
    pass: Option<Pass>,
    mask: Option<([u32; 2], ID3D12Resource)>,
    left: Vec<(Instant, ID3D12Resource)>,
}

// SAFETY: D3D12's objects are free-threaded.
unsafe impl Send for Made {}

static MADE: Mutex<Option<Made>> = Mutex::new(None);

/// Records the combined mask of a picture of `render`; the textures read are at home, as the mask is before and after.
pub(super) fn combined(device: &ID3D12Device, list: &ID3D12GraphicsCommandList7, reactive: Option<(&ID3D12Resource, DXGI_FORMAT)>, glass: (&ID3D12Resource, DXGI_FORMAT), render: [u32; 2]) -> Result<ID3D12Resource, String> {
    let mut all = MADE.lock().unwrap_or_else(|e| e.into_inner());
    let all = all.get_or_insert_default();
    all.left.retain(|(since, _)| since.elapsed() < Duration::from_secs(5));
    if all.mask.as_ref().is_some_and(|m| m.0 != render) {
        all.left.extend(all.mask.take().map(|m| (Instant::now(), m.1)));
    }
    if all.mask.is_none() {
        all.mask = Some((render, texture(device, render, FORMAT)?));
    }
    if all.pass.is_none() {
        all.pass = Some(Pass::new(device, PROGRAM, 2, 2, 1)?);
    }
    let (Some(pass), Some((_, mask))) = (&mut all.pass, &all.mask) else { return Err("no mask".into()) };
    turn(list, mask, Is::Home, Is::Written);
    pass.run(device, list, &render, &[reactive, Some(glass)], &[(mask, FORMAT)], render.map(|s| s.div_ceil(8)));
    turn(list, mask, Is::Written, Is::Home);
    Ok(mask.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_masks_a_pass_can_read_whole_are_combined() {
        let render = [1280, 720];
        assert_eq!(mask_view(61, render, render), Some(DXGI_FORMAT_R8_UNORM));
        assert_eq!(mask_view(60, [1920, 1080], render), Some(DXGI_FORMAT_R8_UNORM));
        assert_eq!([mask_view(56, render, render), mask_view(54, render, render), mask_view(41, render, render)], [Some(DXGI_FORMAT_R16_UNORM), Some(DXGI_FORMAT_R16_FLOAT), Some(DXGI_FORMAT_R32_FLOAT)]);
        // Integers, colours, a smaller one.
        for (format, size) in [(62, render), (28, render), (61, [1279, 720]), (61, [1280, 719])] {
            assert_eq!(mask_view(format, size, render), None, "{format} {size:?}");
        }
    }

    /// The program we embed is signed and is its source's compile.
    #[test]
    fn the_program_is_its_sources_signed_compile() {
        use crate::render::pipelines::tests::{compiled, dxc_is_ours};
        assert!(PROGRAM.starts_with(b"DXBC") && PROGRAM[4..20].iter().any(|&b| b != 0), "compiled with dxil.dll beside dxc.exe");
        let Some(again) = compiled("cs_6_0", include_str!("../../shaders/rr_glass.hlsl")) else { return };
        if !dxc_is_ours() {
            return;
        }
        assert!(again == PROGRAM, "shaders/rr_glass.dxil is not this source's compile: make it again as its header says");
    }

    #[test]
    fn an_unreadable_reactive_mask_is_never_replaced_by_glass() {
        let (title, glass, unreadable) = (Some(Some(1)), Some(Some(2)), Some(None));
        assert_eq!(pair(unreadable, glass), None);
        assert_eq!(pair(title, unreadable), None);
        assert_eq!(pair(title, None), None);
        assert_eq!(pair(title, glass), Some((Some(1), 2)));
        assert_eq!(pair(None, glass), Some((None, 2)));
    }
}
