//! A barrier before the indirect draws of the distant windows' light (`LARP_WINDOW_FENCE`, on unless `0`).
//!
//! At night the lit windows of far buildings are drawn by indirect draws of one pixel program (`PS_DistantWindowEmissivesDeferred`,
//! `a09dcf112c9345a7`), whose arguments and inputs a compute pass of the title's writes just before (`DistanceWindowEmissivesCulling`). The
//! title puts no barrier between the two: the console's queue runs them in order, a PC's card need not. On AMD whole towers then flicker, or
//! show every window lit. Before each such draw the compute writes are made visible to the argument fetch and the programs' reads: one
//! global barrier, nothing else changes. Exact (it adds an order the console keeps by itself); `LARP_WINDOW_FENCE=0` leaves it to compare.
//!
//! From vodka v0.9.2 (`crates/larp-gpu/src/barriers.rs` `Wait::WindowMask`, PR #4360 by Obuk0 and a vodka contributor, GPL-3.0-or-later),
//! also in Fidelity hustler-5 (`render/far_windows.rs`).
use windows::Win32::Graphics::Direct3D12::*;

use super::desc::Pipeline;

/// The distant windows' pixel program.
const WINDOWS: u64 = 0xa09d_cf11_2c93_45a7;

/// What `LARP_WINDOW_FENCE` says: on unless `0` or `off`.
fn said(value: Option<&str>) -> bool {
    !value.is_some_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "0" | "off" | "no" | "false"))
}

fn on() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| {
        let on = said(std::env::var("LARP_WINDOW_FENCE").ok().as_deref());
        if !on {
            tracing::info!("PC renderer: no barrier before the distant windows' draws (LARP_WINDOW_FENCE=0)");
        }
        on
    })
}

/// Whether an indirect draw with this pipeline waits for what the windows' culling wrote.
pub(super) fn waits(of: &Pipeline) -> bool {
    of.graphics.is_some() && of.pixel == Some(WINDOWS) && on()
}

/// The barrier, in `list`, before such a draw.
pub(super) fn barrier(list: &ID3D12GraphicsCommandList7) {
    let barrier = D3D12_GLOBAL_BARRIER {
        SyncBefore: D3D12_BARRIER_SYNC_COMPUTE_SHADING,
        SyncAfter: D3D12_BARRIER_SYNC_EXECUTE_INDIRECT | D3D12_BARRIER_SYNC_ALL_SHADING,
        AccessBefore: D3D12_BARRIER_ACCESS_UNORDERED_ACCESS,
        AccessAfter: D3D12_BARRIER_ACCESS_INDIRECT_ARGUMENT | D3D12_BARRIER_ACCESS_SHADER_RESOURCE,
    };
    let group = D3D12_BARRIER_GROUP { Type: D3D12_BARRIER_TYPE_GLOBAL, NumBarriers: 1, Anonymous: D3D12_BARRIER_GROUP_0 { pGlobalBarriers: &barrier } };
    // SAFETY: an open list; the barrier lives for the call.
    unsafe { list.Barrier(&[group]) };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_is_on_unless_said_otherwise() {
        for (value, on) in [(None, true), (Some("1"), true), (Some(" 0 "), false), (Some("OFF"), false)] {
            assert_eq!(said(value), on, "{value:?}");
        }
    }

    #[test]
    fn only_the_windows_draws_wait() {
        let none = Pipeline { compute: None, mesh: None, vertex: None, pixel: None, graphics: None };
        let draw = |pixel| Pipeline { pixel, vertex: Some(1), graphics: Some(super::super::created::plain()), ..none.clone() };
        assert!(waits(&draw(Some(WINDOWS))));
        assert!(!waits(&draw(Some(WINDOWS ^ 1))));
        assert!(!waits(&draw(None)));
        assert!(!waits(&Pipeline { compute: Some(WINDOWS), ..none }));
    }

    /// The barrier is one D3D12 takes in a graphics list.
    #[test]
    fn the_card_takes_the_barrier() {
        let Some(gpu) = crate::render::testgpu::Gpu::get() else { return };
        gpu.run(barrier);
        // (A list of barriers alone gets the layer's hint that they order nothing.)
        let said: Vec<_> = gpu.complaints().into_iter().filter(|c| !c.contains("recorded only Barrier commands")).collect();
        assert!(said.is_empty(), "{}", said.join(" | "));
    }
}
