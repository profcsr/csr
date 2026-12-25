//! `LARP_D3D12_BG_MODE` (unset: D3D12's own): the driver's background processing of the game's programs, set once the world is first drawn
//! (the engine's pipelines of its start made by then). `no-work` stops new background recompiles, which NVIDIA's crash #1176 was put down to,
//! and may cost speed; `no-profiling` stops the system's profiling; `allowed` and `default` are D3D12's own. Windows takes the first two only
//! with Developer Mode on, which is never touched here: otherwise the log says it stays. A test for one PC, so off unless asked.
//!
//! From vodka v0.9.2 (`larp-gpu/src/host.rs` `apply_background_mode`, `parse_bg_mode`), GPL-3.0-or-later.
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

use windows::Win32::Graphics::Direct3D12::*;
use windows::core::Interface;

/// The mode a value asks for; none: D3D12's own.
fn mode_of(value: &str) -> Option<D3D12_BACKGROUND_PROCESSING_MODE> {
    match value.trim() {
        "" | "default" => None,
        "allowed" => Some(D3D12_BACKGROUND_PROCESSING_MODE_ALLOWED),
        "no-work" => Some(D3D12_BACKGROUND_PROCESSING_MODE_DISABLE_BACKGROUND_WORK),
        "no-profiling" => Some(D3D12_BACKGROUND_PROCESSING_MODE_DISABLE_PROFILING_BY_SYSTEM),
        other => {
            tracing::warn!("LARP_D3D12_BG_MODE: {other:?} is none of default, allowed, no-work, no-profiling: D3D12's own stays");
            None
        }
    }
}

static DONE: AtomicBool = AtomicBool::new(false);

/// A frame begins: once the world is there, the mode asked for is set, once.
pub(super) fn frame_begins() {
    if DONE.load(Relaxed) || !super::frames::world_drawn() {
        return;
    }
    DONE.store(true, Relaxed);
    let value = std::env::var("LARP_D3D12_BG_MODE").unwrap_or_default();
    let (Some(mode), Some(card)) = (mode_of(&value), super::card::get()) else { return };
    // SAFETY: a live device; no event, nothing to be written back.
    let said = card.device.cast::<ID3D12Device6>().and_then(|device| unsafe { device.SetBackgroundProcessingMode(mode, D3D12_MEASUREMENTS_ACTION_KEEP_ALL, None, None) });
    match said {
        Ok(()) => tracing::info!("D3D12: background processing mode {value} set (LARP_D3D12_BG_MODE)"),
        Err(e) => tracing::info!("D3D12: background processing mode stays ({value}: {e}); no-work and no-profiling need Windows' Developer Mode"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_mode_named_changes_the_driver_s() {
        for value in ["", " default ", "invalid"] {
            assert_eq!(mode_of(value), None, "{value:?}");
        }
        assert_eq!(mode_of("allowed"), Some(D3D12_BACKGROUND_PROCESSING_MODE_ALLOWED));
        assert_eq!(mode_of(" no-work"), Some(D3D12_BACKGROUND_PROCESSING_MODE_DISABLE_BACKGROUND_WORK));
        assert_eq!(mode_of("no-profiling"), Some(D3D12_BACKGROUND_PROCESSING_MODE_DISABLE_PROFILING_BY_SYSTEM));
    }
}
