//! The constant depth bias of pipelines that draw to the console's 16-bit depth (`LARP_D16_BIAS`, on unless `0`).
//!
//! The console's formats 118 to 120 are 16-bit depth with stencil; here they are 32-bit float depth with stencil ([`super::formats::plain`]). D3D12
//! applies a pipeline's `DepthBias` in units of the depth format's smallest step: for 16-bit depth `1 / 65535`, for float depth `2^(e - 23)`, `e` the
//! exponent of the primitive's largest depth, so `2^-24` for a depth from 0.5 to 1 and less below. The same number is then at least 256 times
//! smaller a bias than the console's, and shadows drawn with it show acne. It is scaled by 256 (saturating): the console's bias exactly for depths
//! from 0.5 to 1 (`2^24 / 65535` is 256.004), closer to it below and never more than it. The slope-scaled bias and the clamp are in depth's
//! own units on both and stay. A pipeline that changes is compiled once more (before play, as any other).
//!
//! From larp 155x (`crates/larp-gpu/src/pipeline/host.rs`, GPL-3.0-or-later), there on 24-bit depth, after victory-bogdy v2.4.0 (by ByBogdy,
//! `BOGDY_D16_BIAS`, GPL-3.0).
use windows::Win32::Graphics::Direct3D12::D3D12_RASTERIZER_DESC;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT;

/// By how much.
const SCALE: i32 = 256;

fn on() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| said(std::env::var("LARP_D16_BIAS").ok().as_deref()))
}

/// What `LARP_D16_BIAS` says: on unless `0` or `off`.
fn said(value: Option<&str>) -> bool {
    !value.is_some_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "0" | "off" | "no" | "false"))
}

/// Whether `format` is one of the console's 16-bit depth formats.
fn sixteen(format: DXGI_FORMAT) -> bool {
    (118..=120).contains(&format.0)
}

/// The rasterizer as the card takes it, for a pipeline whose depth is the engine's `depth_format`.
pub(super) fn of(rasterizer: &D3D12_RASTERIZER_DESC, depth_format: DXGI_FORMAT) -> D3D12_RASTERIZER_DESC {
    scaled(rasterizer, depth_format, on())
}

fn scaled(rasterizer: &D3D12_RASTERIZER_DESC, depth_format: DXGI_FORMAT, on: bool) -> D3D12_RASTERIZER_DESC {
    if !on || !sixteen(depth_format) || rasterizer.DepthBias == 0 {
        return *rasterizer;
    }
    D3D12_RASTERIZER_DESC { DepthBias: rasterizer.DepthBias.saturating_mul(SCALE), ..*rasterizer }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_D24_UNORM_S8_UINT, DXGI_FORMAT_D32_FLOAT};

    fn biased(bias: i32) -> D3D12_RASTERIZER_DESC {
        D3D12_RASTERIZER_DESC { DepthBias: bias, DepthBiasClamp: 0.01, SlopeScaledDepthBias: 1.5, ..Default::default() }
    }

    #[test]
    fn only_the_constant_bias_on_sixteen_bit_depth_is_scaled() {
        for format in [118, 119, 120] {
            let r = scaled(&biased(-3), DXGI_FORMAT(format), true);
            assert_eq!((r.DepthBias, r.DepthBiasClamp, r.SlopeScaledDepthBias), (-768, 0.01, 1.5));
        }
        for format in [DXGI_FORMAT_D32_FLOAT, DXGI_FORMAT_D24_UNORM_S8_UINT, DXGI_FORMAT(0), DXGI_FORMAT(117), DXGI_FORMAT(121)] {
            assert_eq!(scaled(&biased(5), format, true).DepthBias, 5, "{format:?}");
        }
        assert_eq!(scaled(&biased(5), DXGI_FORMAT(118), false).DepthBias, 5);
        assert_eq!(scaled(&biased(i32::MAX / 2), DXGI_FORMAT(118), true).DepthBias, i32::MAX);
        assert_eq!(scaled(&biased(i32::MIN / 2), DXGI_FORMAT(118), true).DepthBias, i32::MIN);
    }

    /// The console's bias, 16-bit steps, against ours, float steps at the depth's exponent: equal from 0.5 to 1, below that never more.
    #[test]
    fn the_scaled_bias_is_the_consoles_from_half_depth_up() {
        let console = 1.0 / 65535.0;
        for (depth, exact) in [(0.99_f32, true), (0.5, true), (0.3, false), (0.01, false)] {
            let e = (depth.to_bits() >> 23 & 0xff) as i32 - 127;
            let ours = f64::from(SCALE) * 2f64.powi(e - 23);
            if exact {
                assert!((ours / console - 1.0).abs() < 1e-4, "{depth}: {ours} for {console}");
            } else {
                assert!(ours < console && ours > 2f64.powi(e - 23));
            }
        }
    }

    #[test]
    fn it_is_on_unless_said_otherwise() {
        for (value, on) in [(None, true), (Some("1"), true), (Some(""), true), (Some(" 0 "), false), (Some("OFF"), false)] {
            assert_eq!(said(value), on, "{value:?}");
        }
    }
}
