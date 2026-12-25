//! The engine's samplers (`docs/PC_RENDER.md`, "The device").
//!
//! It describes one in the console's words, which name the fields of the card there, and has 16 bytes for it, into which a description of the PC's
//! does not fit. So what is written there is a number: which one of those made so far it is.
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};

use csr_game::settings::{MIP_AUTO, MIP_AUTO_SOFT};
use windows::Win32::Graphics::Direct3D12::*;

use super::records::Numbers;

const TAG: u32 = u32::from_le_bytes(*b"smPC");
/// Room for as many as differ. (The engine has 128 at a time.)
const ROOM: usize = 4096;

/// A sampler's record.
pub(super) type Record = [u32; 4];
/// `D3D12_SAMPLER_DESC` as words.
pub(super) type Desc = [u32; 13];

pub(super) struct Samplers {
    numbers: Numbers<Desc>,
    /// Texels an anisotropic sampler takes at least, and whether those that only mix two levels become such ones.
    finer: (u32, bool),
    /// What is added to the level they read.
    bias: fn() -> f32,
    /// [`POINT_MIP_ANISO`]: off (`None`), or on and whether the card filters anisotropically with point levels.
    bounds: Option<bool>,
}

impl Samplers {
    pub(super) fn new(device: &ID3D12Device) -> Samplers {
        let bounds = point_mip_aniso_on().then(|| point_mips(device));
        if let Some(can) = bounds {
            tracing::info!("PC renderer: samplers kept in D3D12's bounds, anisotropic ones with point levels where the console has them: {can} on this card ({POINT_MIP_ANISO})");
        }
        Samplers { numbers: Numbers::new(ROOM), finer: finer(), bias, bounds }
    }

    /// What the engine keeps for the sampler it describes. `None`: there is no room for another one.
    pub(super) fn record(&self, described: &[u32; 27]) -> Option<Record> {
        let d = match self.bounds {
            Some(point_mips) => compared(moved(sharpened(bounded(plain(described), described, point_mips), self.finer), (self.bias)())),
            None => moved(sharpened(plain(described), self.finer), (self.bias)()),
        };
        // SAFETY: 52 bytes of numbers.
        let words = unsafe { (&raw const d).cast::<Desc>().read() };
        Some([TAG, self.numbers.number(&words)?.into(), 0, 0])
    }

    /// What a record says.
    pub(super) fn read(&self, r: &Record) -> Option<&Desc> {
        (r[0] == TAG).then(|| self.numbers.at(r[1] as usize)).flatten()
    }
}

/// `HUSTLER_ANISO`: as the engine wants it (one texel) unless it says more, up to 16: a change of the picture, so only when asked (larp's
/// defaults; the native renderer's own was 16). `HUSTLER_ANISO_ALL=1`: the others, too.
fn finer() -> (u32, bool) {
    static SAID: OnceLock<(u32, bool)> = OnceLock::new();
    *SAID.get_or_init(|| {
        let var = |name| std::env::var(name).ok();
        let texels = var("HUSTLER_ANISO").and_then(|v| v.trim().parse::<u32>().ok()).map_or(0, |n| n.min(16));
        (texels, var("HUSTLER_ANISO_ALL").is_some_and(|v| v.trim() == "1"))
    })
}

/// What the player wants added to the level of every sampler of surfaces, the bits of it ([`csr_game::settings::Target::MipBias`]).
static BIAS: AtomicU32 = AtomicU32::new(0);

/// Counts for the samplers the engine makes from then on, which it does as it starts.
pub(crate) fn set_bias(bias: Option<f64>) {
    BIAS.store((bias.unwrap_or(0.0) as f32).to_bits(), Relaxed);
}

fn bias() -> f32 {
    let wanted = f32::from_bits(BIAS.load(Relaxed));
    if wanted == 0.0 {
        return 0.0;
    }
    let part = super::upscaler::part();
    let added = added(wanted, part);
    static SAID: std::sync::Once = std::sync::Once::new();
    SAID.call_once(|| tracing::info!("PC renderer: {added:+.3} is added to the level of textures (part of the output that is drawn: {part:?})"));
    added
}

/// `part`: how much of the output's width is drawn for an upscaler of ours. The scene has fewer pixels than the screen then, and textures would be read
/// a level too coarse for it; NVIDIA's guide for DLSS wants one level more on top.
fn added(wanted: f32, part: Option<f32>) -> f32 {
    let coarser = part.filter(|&p| p > 0.0).map(f32::log2);
    match f64::from(wanted) {
        MIP_AUTO => coarser.map_or(0.0, |c| c - 1.0),
        MIP_AUTO_SOFT => coarser.unwrap_or(0.0),
        _ => wanted,
    }
}

/// With `bias` added to the level it reads. (Not where a sampler compares, or takes the least or greatest, or reads one level alone, or mixes no texels:
/// those are for calculations. From an earlier fork's `mip_bias.rs`, GPL-3.0-or-later; see NOTICE.md.)
fn moved(mut d: D3D12_SAMPLER_DESC, bias: f32) -> D3D12_SAMPLER_DESC {
    let filter = d.Filter.0;
    let looks = filter >> 7 == 0 && d.ComparisonFunc.0 <= 1 && d.MinLOD < d.MaxLOD && filter & 0x54 != 0;
    if bias != 0.0 && looks {
        d.MipLODBias = (d.MipLODBias + bias).clamp(D3D12_MIP_LOD_BIAS_MIN, D3D12_MIP_LOD_BIAS_MAX);
    }
    d
}

/// The engine's description as the PC has it. Its words: flags; how it mixes texels when it magnifies and when it shrinks (0 not, 1 four of them,
/// 2 and 3 the same with several samples), levels (0: there is only the first, 1 not, 2 two of them) and depth; what it makes of the texels (0 their mix,
/// 1 the least, 2 the greatest); how it goes on past the edges, three words; the least and the greatest level and what is added to it (decimals);
/// another such; samples; two words on those; the comparison; the colour past the edges, four words; the rest is the console's.
fn plain(w: &[u32; 27]) -> D3D12_SAMPLER_DESC {
    const COMPARES: std::ops::RangeInclusive<u32> = 2..=7;
    let number = |i: usize| f32::from_bits(w[i]);
    let mixes = |f: u32| u32::from(f == 1 || f == 3);
    let several = w[1] >= 2 || w[2] >= 2;
    // (There the instruction says that it compares, and the sampler only how. Here a sampler that compares is another one.)
    let makes = match w[5] {
        1 => 2,
        2 => 3,
        _ => u32::from(COMPARES.contains(&w[16])),
    };
    let filter = if several { 0x55 } else { mixes(w[2]) << 4 | mixes(w[1]) << 2 | u32::from(w[3] == 2) };
    let past = |i: usize| D3D12_TEXTURE_ADDRESS_MODE(w[i] as i32);
    D3D12_SAMPLER_DESC {
        Filter: D3D12_FILTER((makes << 7 | filter) as i32),
        AddressU: past(6),
        AddressV: past(7),
        AddressW: past(8),
        MipLODBias: number(11),
        MaxAnisotropy: if several { w[13].clamp(1, 16) } else { 1 },
        ComparisonFunc: D3D12_COMPARISON_FUNC(w[16].max(1) as i32),
        BorderColor: [17, 18, 19, 20].map(number),
        MinLOD: number(9),
        MaxLOD: number(if w[3] == 0 { 9 } else { 10 }),
    }
}

/// The picture setting of every game on the PC: surfaces seen at a slant are read with up to `texels` samples. (Not where a sampler compares, or takes
/// the least or greatest, or reads one level alone: those are for calculations.)
fn sharpened(mut d: D3D12_SAMPLER_DESC, (texels, all): (u32, bool)) -> D3D12_SAMPLER_DESC {
    let filter = d.Filter.0;
    let looks = filter >> 7 == 0 && d.ComparisonFunc.0 <= 1 && d.MinLOD < d.MaxLOD;
    let (several, two_levels) = (filter & 0x40 != 0, filter & 0x15 == 0x15);
    if texels >= 2 && looks && (several || two_levels && all) {
        // (One that is anisotropic already keeps how it reads its levels.)
        if !several {
            d.Filter = D3D12_FILTER_ANISOTROPIC;
        }
        d.MaxAnisotropy = d.MaxAnisotropy.max(texels).min(16);
    }
    d
}

/// `LARP_SAMPLER_POINT_MIP_ANISO=1` (off unless asked): the engine's samplers as upstream #6531 makes them. An anisotropic one whose console
/// levels are read by point (or not at all) reads them by point where the card says it can (`D3D12_OPTIONS19::AnisoFilterWithPointMipSupported`),
/// where it otherwise mixes two; anisotropic on both axes at one sample is one point read, as the console takes it (Legend 7f2938b); and every
/// field is kept in D3D12's bounds (edges and comparisons outside the API's, levels and bias that are no number or infinite, edge colours
/// outside 0 to 1, a greatest level under the least). A change of how textures look, so off until an A/B says otherwise. From our earlier
/// larp (picks155x `crates/larp-gpu/src/sampler.rs`, after upstream larp #6531), GPL-3.0-or-later.
const POINT_MIP_ANISO: &str = "LARP_SAMPLER_POINT_MIP_ANISO";

fn point_mip_aniso_on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| super::screen::on(POINT_MIP_ANISO))
}

/// Whether the card filters anisotropically with point levels (`D3D12_OPTIONS19`; a runtime that does not know the question: no).
fn point_mips(device: &ID3D12Device) -> bool {
    let mut said = D3D12_FEATURE_DATA_D3D12_OPTIONS19::default();
    // SAFETY: a plain query into a struct of its size.
    let known = unsafe { device.CheckFeatureSupport(D3D12_FEATURE_D3D12_OPTIONS19, (&raw mut said).cast(), size_of_val(&said) as u32) };
    known.is_ok() && said.AnisoFilterWithPointMipSupported.as_bool()
}

/// [`plain`]'s `d` of the console's words `w` kept in D3D12's bounds, its comparison aside ([`compared`]), with [`POINT_MIP_ANISO`]'s filters.
fn bounded(mut d: D3D12_SAMPLER_DESC, w: &[u32; 27], point_mips: bool) -> D3D12_SAMPLER_DESC {
    let reduction = d.Filter.0 as u32 & 0x180;
    let point_levels = w[3] != 2;
    if w[1] == 2 && w[2] == 2 && w[13] == 1 {
        // Anisotropic point on both axes at one sample: a single point read, its levels as the console has them.
        d.Filter = D3D12_FILTER((reduction | u32::from(!point_levels)) as i32);
        d.MaxAnisotropy = 1;
    } else if d.Filter.0 & 0x40 != 0 {
        d.Filter = D3D12_FILTER((reduction | 0x54 | u32::from(!point_levels || !point_mips)) as i32);
    }
    let edge = |m: D3D12_TEXTURE_ADDRESS_MODE| if (1..=5).contains(&m.0) { m } else { D3D12_TEXTURE_ADDRESS_MODE_CLAMP };
    (d.AddressU, d.AddressV, d.AddressW) = (edge(d.AddressU), edge(d.AddressV), edge(d.AddressW));
    d.MipLODBias = if d.MipLODBias.is_nan() { 0.0 } else { d.MipLODBias.clamp(D3D12_MIP_LOD_BIAS_MIN, D3D12_MIP_LOD_BIAS_MAX) };
    d.BorderColor = d.BorderColor.map(|c| if c.is_nan() { 0.0 } else { c.clamp(D3D12_MIN_BORDER_COLOR_COMPONENT, D3D12_MAX_BORDER_COLOR_COMPONENT) });
    let level = |v: f32, or: f32| if v.is_nan() { or } else { v.clamp(-D3D12_FLOAT32_MAX, D3D12_FLOAT32_MAX) };
    d.MinLOD = level(d.MinLOD, 0.0);
    d.MaxLOD = if w[3] == 0 { d.MinLOD } else { level(d.MaxLOD, d.MinLOD).max(d.MinLOD) };
    d
}

/// The comparison of `d` in D3D12's bounds: a sampler that compares keeps a function of the API's (else never), the others say never.
fn compared(mut d: D3D12_SAMPLER_DESC) -> D3D12_SAMPLER_DESC {
    let compares = d.Filter.0 as u32 & 0x180 == 0x80;
    if !compares || !(1..=8).contains(&d.ComparisonFunc.0) {
        d.ComparisonFunc = D3D12_COMPARISON_FUNC_NEVER;
    }
    d
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::textures::as_desc;

    fn described(filters: [u32; 3], makes: u32, compares: u32) -> [u32; 27] {
        let mut w = [0; 27];
        w[1..4].copy_from_slice(&filters);
        (w[5], w[16]) = (makes, compares);
        w[6..9].copy_from_slice(&[1, 2, 3]);
        (w[9], w[10], w[11], w[13]) = (0, 8f32.to_bits(), (-0.5f32).to_bits(), 1);
        w[17..21].copy_from_slice(&[1f32, 0.5, 0.25, 1.0].map(f32::to_bits));
        w
    }

    #[test]
    fn a_sampler_is_the_same_on_the_pc() {
        let filter = |filters, makes, compares| plain(&described(filters, makes, compares)).Filter;
        assert_eq!(filter([0, 0, 1], 0, 0), D3D12_FILTER_MIN_MAG_MIP_POINT);
        assert_eq!(filter([1, 1, 2], 0, 0), D3D12_FILTER_MIN_MAG_MIP_LINEAR);
        assert_eq!(filter([1, 0, 1], 0, 0), D3D12_FILTER_MIN_POINT_MAG_LINEAR_MIP_POINT);
        assert_eq!(filter([1, 1, 1], 0, 4), D3D12_FILTER_COMPARISON_MIN_MAG_LINEAR_MIP_POINT);
        assert_eq!(filter([1, 1, 1], 0, 8), D3D12_FILTER_MIN_MAG_LINEAR_MIP_POINT, "always is no comparison");
        assert_eq!(filter([1, 1, 2], 1, 0), D3D12_FILTER_MINIMUM_MIN_MAG_MIP_LINEAR);
        assert_eq!(filter([0, 0, 1], 2, 0), D3D12_FILTER_MAXIMUM_MIN_MAG_MIP_POINT);
        assert_eq!(filter([3, 3, 2], 0, 0), D3D12_FILTER_ANISOTROPIC);
        let d = plain(&described([3, 3, 2], 0, 0));
        assert_eq!((d.AddressU.0, d.AddressV.0, d.AddressW.0, d.MaxAnisotropy, d.ComparisonFunc.0), (1, 2, 3, 1, 1));
        assert_eq!((d.MipLODBias, d.MinLOD, d.MaxLOD, d.BorderColor), (-0.5, 0.0, 8.0, [1.0, 0.5, 0.25, 1.0]));
        assert_eq!(plain(&described([1, 1, 0], 0, 0)).MaxLOD, 0.0, "only the first level");
    }

    #[test]
    fn slanted_surfaces_are_read_with_more_texels() {
        let of = |filters, makes, compares, finer| {
            let d = sharpened(plain(&described(filters, makes, compares)), finer);
            (d.Filter, d.MaxAnisotropy)
        };
        assert_eq!(of([3, 3, 2], 0, 0, (16, false)), (D3D12_FILTER_ANISOTROPIC, 16));
        assert_eq!(of([3, 3, 2], 0, 0, (0, false)), (D3D12_FILTER_ANISOTROPIC, 1));
        assert_eq!(of([1, 1, 2], 0, 0, (16, false)), (D3D12_FILTER_MIN_MAG_MIP_LINEAR, 1));
        assert_eq!(of([1, 1, 2], 0, 0, (8, true)), (D3D12_FILTER_ANISOTROPIC, 8));
        assert_eq!(of([1, 1, 2], 0, 4, (8, true)), (D3D12_FILTER_COMPARISON_MIN_MAG_MIP_LINEAR, 1));
        assert_eq!(of([3, 3, 2], 2, 0, (8, true)), (D3D12_FILTER_MAXIMUM_ANISOTROPIC, 1));
        assert_eq!(of([3, 3, 0], 0, 0, (8, true)), (D3D12_FILTER_ANISOTROPIC, 1), "one level");
    }

    #[test]
    fn surfaces_are_read_finer_or_coarser() {
        let near = |a: f32, b: f32| assert!((a - b).abs() < 1e-3, "{a} {b}");
        let (auto, soft) = (MIP_AUTO as f32, MIP_AUTO_SOFT as f32);
        near(added(auto, Some(0.5)), -2.0);
        near(added(auto, Some(2.0 / 3.0)), -1.585);
        near(added(soft, Some(0.5)), -1.0);
        assert_eq!([added(auto, None), added(soft, None), added(-1.5, None), added(0.5, Some(0.5))], [0.0, 0.0, -1.5, 0.5]);
        let of = |filters, makes, compares, by| moved(plain(&described(filters, makes, compares)), by).MipLODBias;
        assert_eq!(of([1, 1, 2], 0, 0, -1.0), -1.5, "on top of the engine's own");
        assert_eq!(of([3, 3, 2], 0, 0, -20.0), D3D12_MIP_LOD_BIAS_MIN);
        for kept in [of([1, 1, 2], 0, 4, -1.0), of([1, 1, 2], 1, 0, -1.0), of([1, 1, 0], 0, 0, -1.0), of([0, 0, 2], 0, 0, -1.0), of([1, 1, 2], 0, 0, 0.0)] {
            assert_eq!(kept, -0.5);
        }
    }

    #[test]
    fn a_record_says_which_sampler_it_is() {
        let all = Samplers { numbers: Numbers::new(2), finer: (16, false), bias: || 0.0, bounds: None };
        let (a, b) = (described([1, 1, 2], 0, 0), described([0, 0, 1], 0, 0));
        let (first, second) = (all.record(&a).unwrap(), all.record(&b).unwrap());
        assert_ne!(first, second);
        assert_eq!(all.record(&a), Some(first));
        let d: D3D12_SAMPLER_DESC = as_desc(all.read(&second).unwrap());
        assert_eq!((d.Filter, d.MaxLOD), (D3D12_FILTER_MIN_MAG_MIP_POINT, 8.0));
        assert!(all.record(&described([3, 3, 2], 0, 0)).is_none(), "there is no room");
        assert!(all.read(&[0; 4]).is_none() && all.read(&[TAG, 7, 0, 0]).is_none());
    }
    #[test]
    fn samplers_in_bounds_read_point_levels_where_the_card_can() {
        let of = |w: &[u32; 27], can: bool| compared(moved(sharpened(bounded(plain(w), w, can), (0, false)), 0.0));
        // Anisotropic with point levels: by point where the card can, else two levels mixed; linear levels stay so.
        let point = described([3, 3, 1], 0, 0);
        assert_eq!(plain(&point).Filter, D3D12_FILTER_ANISOTROPIC);
        assert_eq!(of(&point, true).Filter, D3D12_FILTER_MIN_MAG_ANISOTROPIC_MIP_POINT);
        assert_eq!(of(&point, false).Filter, D3D12_FILTER_ANISOTROPIC);
        assert_eq!(of(&described([3, 3, 2], 0, 0), true).Filter, D3D12_FILTER_ANISOTROPIC);
        assert_eq!(of(&described([3, 3, 1], 1, 0), true).Filter, D3D12_FILTER_MINIMUM_MIN_MAG_ANISOTROPIC_MIP_POINT);
        assert_eq!(of(&described([3, 3, 1], 0, 4), true).Filter, D3D12_FILTER_COMPARISON_MIN_MAG_ANISOTROPIC_MIP_POINT);
        // More samples asked for keep the point levels.
        let more = sharpened(bounded(plain(&point), &point, true), (16, false));
        assert_eq!((more.Filter, more.MaxAnisotropy), (D3D12_FILTER_MIN_MAG_ANISOTROPIC_MIP_POINT, 16));
        // Anisotropic point at one sample: one point read.
        let mut one = described([2, 2, 2], 0, 0);
        assert_eq!(of(&one, true).Filter, D3D12_FILTER_MIN_MAG_POINT_MIP_LINEAR);
        one[3] = 1;
        assert_eq!((of(&one, true).Filter, of(&one, true).MaxAnisotropy), (D3D12_FILTER_MIN_MAG_MIP_POINT, 1));
        one[13] = 4;
        assert_eq!(of(&one, true).Filter, D3D12_FILTER_MIN_MAG_ANISOTROPIC_MIP_POINT);
    }

    #[test]
    fn samplers_in_bounds_keep_every_field_in_the_api_s() {
        let mut w = described([1, 1, 2], 0, 0);
        (w[6], w[7], w[8]) = (0, 9, 5);
        (w[9], w[10], w[11]) = (f32::NAN.to_bits(), 2f32.to_bits(), f32::NAN.to_bits());
        w[17..21].copy_from_slice(&[f32::NAN, 2.0, -1.0, 0.5].map(f32::to_bits));
        w[16] = 8;
        let d = compared(bounded(plain(&w), &w, true));
        assert_eq!((d.AddressU, d.AddressV, d.AddressW), (D3D12_TEXTURE_ADDRESS_MODE_CLAMP, D3D12_TEXTURE_ADDRESS_MODE_CLAMP, D3D12_TEXTURE_ADDRESS_MODE(5)));
        assert_eq!((d.MinLOD, d.MaxLOD, d.MipLODBias, d.BorderColor), (0.0, 2.0, 0.0, [0.0, 1.0, 0.0, 0.5]));
        assert_eq!(d.ComparisonFunc, D3D12_COMPARISON_FUNC_NEVER, "no comparison: never");
        (w[9], w[10]) = (4f32.to_bits(), 1f32.to_bits());
        let d = bounded(plain(&w), &w, true);
        assert_eq!((d.MinLOD, d.MaxLOD), (4.0, 4.0), "the greatest level never under the least");
        (w[10], w[11]) = (f32::INFINITY.to_bits(), (-40f32).to_bits());
        let d = bounded(plain(&w), &w, true);
        assert_eq!((d.MaxLOD, d.MipLODBias), (D3D12_FLOAT32_MAX, D3D12_MIP_LOD_BIAS_MIN));
        assert_eq!(compared(plain(&described([1, 1, 1], 0, 4))).ComparisonFunc, D3D12_COMPARISON_FUNC(4), "a comparison keeps its function");
    }

    #[test]
    fn sampler_bounds_change_nothing_unasked() {
        // Off, every sampler is made as plain makes it: only an anisotropic one with more samples asked for keeps reading two levels.
        for filters in [[3, 3, 1], [3, 3, 2], [1, 1, 2], [2, 2, 1]] {
            let w = described(filters, 0, 0);
            let d = sharpened(plain(&w), (16, true));
            assert!(d.Filter == D3D12_FILTER_ANISOTROPIC || d.Filter == plain(&w).Filter, "{filters:?}");
        }
    }

}
