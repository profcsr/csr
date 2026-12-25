//! `LARP_EXACT_TRIG` (off unless `1`, `on`, `true` or `yes`): `v_sin_f32` / `v_cos_f32` (and
//! their f16 forms) as the sine and cosine of the angle in turns rounded to nearest, instead of
//! the host's `Sin` / `Cos` of the angle scaled to radians (`Lower::trig_turns`, which can be
//! a few units in the last place away). Closer to the console's results; costs ALU (about a
//! dozen f64 operations per instruction, which RDNA 2 runs at a sixteenth of the f32 rate), so
//! a launcher option. Idea and reference from PengVIn (`pengvin-shader/src/spirv/turns.rs`,
//! GPL-3.0-or-later): its fixed-point `turns_fixed` is this module's test reference.
//!
//! The form ([`model`] is its CPU twin, operation for operation):
//! - the whole turns are taken off (`x - round_even(x)`, exact) and the size of what is left is
//!   folded into an eighth of a turn, `s` (`size`, `0.25 - size` or `0.5 - size`, each exact),
//!   with which of sine or cosine of `s` gives the result and its sign;
//! - `s` goes to f64 (exact), `u = s * s` (exact: 48 bits), and the Taylor series of
//!   `cos(2 pi s)` or `sin(2 pi s) / s` in `u` to the ninth term by Horner with fused f64
//!   multiply-adds (`dx.op.fma`), each coefficient the f64 nearest to it; the error is about
//!   1e-16 of the value, so the f32 the result rounds to is the nearest one but where the value
//!   lies within that of a midpoint between two f32 (none in the tests' angles);
//! - as the hardware: a size below the least normal f32 counts as 0 (sine +0, cosine 1), a zero
//!   result is +0, the sine of a zero is that zero, infinities and NaN give NaN.
//!
//! Measured since (build 130, `trig_probe_the_hosts_functions` in `buffer_tests.rs`, RX 6700
//! XT): the RDNA 2 instruction itself is not the nearest f32. Fed the very operand (see
//! [`hardware_turns`]), it gives [`model`]'s bits for 12 % of sines and 53 % of cosines (most
//! others 1 to 5 units in the last place away, more where the sine is near 0), and its value
//! for an angle past half a turn is not always that of the angle's fraction. So the series
//! (`LARP_EXACT_TRIG=1`) is the true sine and cosine rounded, not the console's bits, if the
//! console's RDNA 2 GPU computes as the RX 6700 XT's does. `LARP_EXACT_TRIG=all_fast` gives the
//! console's operand to the host's own instruction on RDNA 2 hosts instead, at no cost.

use std::sync::OnceLock;

/// `(-1)^k (2 pi)^(2k+1) / (2k+1)!`, k = 0..=8, each the nearest f64 (the series of
/// `sin(2 pi s) / s` in `u = s^2`).
pub(crate) const SIN: [u64; 9] = [
    0x4019_21fb_5444_2d18,
    0xc044_abbc_e625_be53,
    0x4054_66bc_6775_aae2,
    0xc053_2d2c_ce62_bd86,
    0x4045_0783_487e_e782,
    0xc02e_3074_fde8_871f,
    0x400e_8f43_4d01_8d63,
    0xbfe6_fadb_9f15_5744,
    0x3fba_aec3_2af9_3359,
];

/// `(-1)^k (2 pi)^(2k) / (2k)!`, k = 0..=8, each the nearest f64 (the series of `cos(2 pi s)`).
pub(crate) const COS: [u64; 9] = [
    0x3ff0_0000_0000_0000,
    0xc033_bd3c_c9be_45de,
    0x4050_3c1f_081b_5ac4,
    0xc055_5d3c_7e3c_bffa,
    0x404e_1f50_6891_babb,
    0xc03a_6d1f_2a20_4a8c,
    0x401f_9d38_a376_3cc3,
    0xbffb_6e24_f44b_128f,
    0x3fd2_0c62_c2f2_d7f5,
];

#[cfg(test)]
thread_local! {
    /// For tests on this thread: override [`on`].
    pub(crate) static TEST_EXACT_TRIG: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
    /// For tests on this thread: `v_sin_f32` / `v_cos_f32` as the host's bare `Sin` / `Cos` of
    /// the operand (taken as radians), to see what the host's own functions give.
    pub(crate) static TEST_RAW_TRIG: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// For tests on this thread: override [`hardware_turns`].
    pub(crate) static TEST_HARDWARE_TURNS: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
}

/// What `LARP_EXACT_TRIG` asks for (read once).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Mode {
    /// Unset or anything else: the default form (`Lower::trig_turns`).
    Off,
    /// `1`, `on`, `true`, `yes`: the f64 series at every site (the nearest f32, [`model`]).
    Series,
    /// `all_fast`: every site gives the console's hardware bits where the host can
    /// ([`hardware_turns`]: AMD RDNA 2); elsewhere the default form.
    AllFast,
}

/// `LARP_EXACT_TRIG` as asked.
pub(crate) fn parse(value: Option<&str>) -> Mode {
    match value.map(|v| v.trim().to_ascii_lowercase()).as_deref() {
        Some("1" | "on" | "true" | "yes") => Mode::Series,
        Some("all_fast" | "all-fast") => Mode::AllFast,
        _ => Mode::Off,
    }
}

fn mode() -> Mode {
    static MODE: OnceLock<Mode> = OnceLock::new();
    *MODE.get_or_init(|| parse(std::env::var("LARP_EXACT_TRIG").ok().as_deref()))
}

/// Whether the f64 series is on for this run (`LARP_EXACT_TRIG=1`).
pub(crate) fn on() -> bool {
    #[cfg(test)]
    if let Some(on) = TEST_EXACT_TRIG.get() {
        return on;
    }
    mode() == Mode::Series
}

/// Whether `v_sin_f32` / `v_cos_f32` hand the host's own turns instruction the console's
/// operand (`Lower::trig_turns_hardware`): `LARP_EXACT_TRIG=all_fast` on an AMD RDNA 2 host,
/// whose `v_sin_f32` / `v_cos_f32` are the console's GPU's. Measured on an RX 6700 XT
/// (`trig_probe_the_hosts_functions`, `buffer_tests.rs`): AMD's compiler makes DXIL `Sin(r)` /
/// `Cos(r)` a multiply by `fl32(1 / (2 pi))` and the turns instruction (no other step: the
/// result is a function of the product for 5.2 million `r`), and that instruction is not the
/// nearest f32 to the sine ([`model`] gives its bits for 12 % of sines and 53 % of cosines;
/// it is mostly 1 to 5 units in the last place away), so on RDNA 2 the console's bits come
/// from the hardware and not from any series. Other AMD architectures are not taken until
/// their instruction is shown to give the same bits.
pub(crate) fn hardware_turns() -> bool {
    #[cfg(test)]
    if let Some(on) = TEST_HARDWARE_TURNS.get() {
        return on;
    }
    mode() == Mode::AllFast
        && super::lower::host_is_amd()
        && super::lower::host_amd_arch() == super::lower::AmdArch::Rdna2
}

/// For the shader cache's key: the form this host takes under `LARP_EXACT_TRIG` where it
/// depends on the host (`None` where it does not).
pub(crate) fn key() -> Option<&'static str> {
    hardware_turns().then_some("LARP_EXACT_TRIG=rdna2")
}

/// `fl32(2 pi)` and `fl32(1 / (2 pi))` (the hardware's inline constant 248).
pub(crate) const TAU: u32 = 0x40c9_0fdb;
pub(crate) const INV_TAU: u32 = 0x3e22_f983;

/// The radians `Lower::trig_turns_hardware` gives the host's `Sin` / `Cos` for `t` turns,
/// operation for operation: `r0 = t * fl32(2 pi)`, and where `r0 * fl32(1 / (2 pi))` is not
/// `t`, `r0` one unit in the last place towards it. Where some f32 `r` has
/// `fl32(r * fl32(1 / (2 pi))) == t`, this is one (`hardware_turns_reach_every_reachable_turn`).
#[cfg(test)]
pub(crate) fn radians(t: f32) -> f32 {
    let (tau, inv) = (f32::from_bits(TAU), f32::from_bits(INV_TAU));
    let r0 = t * tau;
    let p0 = r0 * inv;
    let step: i32 = if p0.abs() < t.abs() { 1 } else { -1 };
    let r1 = f32::from_bits(r0.to_bits().wrapping_add_signed(step));
    if p0 == t { r0 } else { r1 }
}

/// The fold of an angle's size: (which series, `s`, whether a non-zero result is negated).
/// `near`: up to an eighth of a turn; `below_far`: below three eighths.
#[cfg(test)]
fn fold(turn: f32, size: f32, cosine: bool) -> (bool, f32, bool) {
    let near = size <= 0.125;
    let below_far = size < 0.375;
    let mid = !near && below_far;
    let left = 0.25 - size;
    let far_s = 0.5 - size;
    if cosine {
        let s = if near { size } else if below_far { left.abs() } else { far_s };
        let neg = if near { false } else if below_far { left < 0.0 } else { true };
        (!mid, s, neg)
    } else {
        let s = if near { size } else if below_far { left } else { far_s };
        (mid, s, turn < 0.0)
    }
}

/// What the emitted form gives for `x` turns, operation for operation (fused f64 multiply-adds
/// as `dx.op.fma`, f64 to f32 to nearest even).
#[cfg(test)]
pub(crate) fn model(x: f32, cosine: bool) -> f32 {
    let turn = x - x.round_ties_even();
    let size = turn.abs();
    let size = if size < f32::MIN_POSITIVE { 0.0 } else { size };
    let (use_cos, s, neg) = fold(turn, size, cosine);
    let sd = f64::from(s);
    let u = sd * sd;
    let c = |k: usize| f64::from_bits(if use_cos { COS[k] } else { SIN[k] });
    let mut p = c(8);
    for k in (0..8).rev() {
        p = p.mul_add(u, c(k));
    }
    let v = (if use_cos { p } else { sd * p }) as f32;
    let r = if neg && v != 0.0 { -0.0 - v } else { v };
    if !cosine && x == 0.0 { x } else { r }
}

#[cfg(test)]
/// PengVIn's `turns_fixed` (f32 only), the reference: the series in Q7.57 fixed point.
pub(crate) mod reference {
    /// `2 pi`, Q3.61.
    const SIN_C0: u64 = 0xc90f_daa2_2168_c235;
    /// `(2 pi)^(2k+1) / (2k+1)!` for k = 1..=10, Q7.57 (index 0 unused).
    const SIN_C: [u64; 11] = [
        0,
        0x52ae_f398_96f9_4afb,
        0xa335_e33b_ad57_0e92,
        0x9969_6673_15ec_2df3,
        0x541e_0d21_fb9e_06e4,
        0x1e30_74fd_e887_1f62,
        0x07a3_d0d3_4063_58cd,
        0x016f_adb9_f155_7439,
        0x0035_5d86_55f2_66b2,
        0x0006_2901_0847_e552,
        0x0000_943b_8106_a967,
    ];
    /// `(2 pi)^(2k) / (2k)!` for k = 1..=10, Q7.57 (index 0 unused).
    const COS_C: [u64; 11] = [
        0,
        0x277a_7993_7c8b_bcb5,
        0x81e0_f840_dad6_1d9b,
        0xaae9_e3f1_e5ff_cfe3,
        0x787d_41a2_46ea_ebd2,
        0x34da_3e54_4095_1753,
        0x0fce_9c51_bb1e_6147,
        0x036d_c49e_8962_51e6,
        0x0090_6316_1796_bfa5,
        0x0012_a0c5_91af_8314,
        0x0001_ef6e_308d_6d1c,
    ];
    const ONE: u64 = 1 << 61;

    fn parts(n: f32) -> (u32, i32) {
        let bits = n.to_bits();
        if bits & 0x7f80_0000 == 0 {
            return (0, 0);
        }
        (bits & 0x7f_ffff | 0x80_0000, ((bits >> 23) & 0xff) as i32 - 150)
    }

    fn round(x: u128, k: i32) -> f32 {
        let (p, emin) = (24, -126);
        let e = 127 - x.leading_zeros() as i32 - k;
        if e < emin {
            return 0.0;
        }
        let quantum = e.max(emin) - (p - 1);
        let s = quantum + k;
        let q = (x >> s) as u32;
        let rest = x & ((1u128 << s) - 1);
        let half_way = 1u128 << (s - 1);
        let q = if rest > half_way || (rest == half_way && q & 1 == 1) { q + 1 } else { q };
        f32::from_bits((((e - emin) as u32) << 23).wrapping_add(q))
    }

    fn series(m: u32, e: i32, cosine: bool) -> f32 {
        if m == 0 && !cosine {
            return 0.0;
        }
        let m = u64::from(m);
        let shift = 2 * e + 64;
        let u = match shift {
            _ if m == 0 => 0,
            0.. => (m * m) << shift,
            -63..0 => (m * m) >> -shift,
            _ => 0,
        };
        let c = if cosine { &COS_C } else { &SIN_C };
        let mul = |b: u64, u: u64| u128::from(b) * u128::from(u);
        let mut b = c[10];
        for k in (1..10).rev() {
            b = c[k] - (mul(b, u) >> 64) as u64;
        }
        let r = if cosine { ONE } else { SIN_C0 } - (mul(b, u) >> 60) as u64;
        if cosine { round(u128::from(r), 61) } else { round(u128::from(m) * u128::from(r), 61 - e) }
    }

    pub fn turns_fixed(angle: f32, cosine: bool) -> f32 {
        if !angle.is_finite() {
            return f32::NAN;
        }
        let turn = angle - angle.round_ties_even();
        let size = turn.abs();
        if !cosine {
            if angle == 0.0 {
                return angle;
            }
            let v = if size <= 0.125 {
                let (m, e) = parts(size);
                series(m, e, false)
            } else if size < 0.375 {
                let (m, e) = parts(0.25 - size);
                series(m, e, true)
            } else {
                let (m, e) = parts(0.5 - size);
                series(m, e, false)
            };
            if v != 0.0 && turn < 0.0 { -v } else { v }
        } else if size <= 0.125 {
            let (m, e) = parts(size);
            series(m, e, true)
        } else if size < 0.375 {
            let left = 0.25 - size;
            let (m, e) = parts(left.abs());
            let v = series(m, e, false);
            if v != 0.0 && left < 0.0 { -v } else { v }
        } else {
            let (m, e) = parts(0.5 - size);
            -series(m, e, true)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Whether some f32 `r` has `fl32(r * fl32(1 / (2 pi))) == t` (any such `r` lies within
    /// one unit in the last place of `t / fl32(1 / (2 pi))`).
    fn reachable(t: f32) -> bool {
        let inv = f32::from_bits(INV_TAU);
        let r = (f64::from(t) / f64::from(inv)) as f32;
        (-2i32..=2).any(|k| f32::from_bits(r.to_bits().wrapping_add_signed(k)) * inv == t)
    }

    /// [`radians`] over the normal f32 of `bits` (positive; the negative are their mirror):
    /// (turns, those reachable, those [`radians`] misses).
    fn reach(bits: impl Iterator<Item = u32>) -> (u64, u64, u64) {
        let inv = f32::from_bits(INV_TAU);
        let (mut n, mut reach, mut miss) = (0, 0, 0);
        for b in bits {
            let t = f32::from_bits(b);
            n += 1;
            if reachable(t) {
                reach += 1;
                miss += u64::from(radians(t) * inv != t);
            }
        }
        (n, reach, miss)
    }

    /// [`radians`] finds an `r` for every turn some `r` reaches: a stride of the normal f32
    /// from 2^-125 to 2^37 (and the full range in `..._everywhere`, by hand).
    #[test]
    fn hardware_turns_reach_every_reachable_turn() {
        let (n, reach, miss) = reach((0x0100_0000..0x5200_0000u32).step_by(1009));
        assert_eq!(miss, 0, "{miss} of {reach} reachable ({n} turns) missed");
        assert!(reach * 100 > n * 80, "{reach} of {n}");
        for t in [0.0f32, -0.0, 0.5, -0.5, 0.25, 1.0, 3.0, -3.0, 255.75] {
            assert_eq!(reachable(t), radians(t) * f32::from_bits(INV_TAU) == t, "{t}");
        }
    }

    /// [`hardware_turns_reach_every_reachable_turn`] over every normal f32 whose radians are
    /// finite (run by hand: `--ignored`, about a minute on 12 threads).
    #[test]
    #[ignore]
    fn hardware_turns_reach_every_reachable_turn_everywhere() {
        let top = (f32::MAX * f32::from_bits(INV_TAU)).to_bits();
        let chunks: Vec<(u32, u32)> = (0..48u32).map(|k| {
            let span = (top - 0x0100_0000) / 48 + 1;
            (0x0100_0000 + k * span, (0x0100_0000 + (k + 1) * span).min(top))
        }).collect();
        let total = std::sync::Mutex::new((0u64, 0u64, 0u64));
        std::thread::scope(|scope| {
            for part in chunks.chunks(4) {
                let total = &total;
                scope.spawn(move || {
                    for &(lo, hi) in part {
                        let (n, r, m) = reach(lo..hi);
                        let mut t = total.lock().unwrap();
                        t.0 += n;
                        t.1 += r;
                        t.2 += m;
                    }
                });
            }
        });
        let (n, reach, miss) = *total.lock().unwrap();
        eprintln!("{n} normal turns: {reach} reachable ({:.2} %), {miss} missed", reach as f64 * 100.0 / n as f64);
        assert_eq!(miss, 0);
    }

    #[test]
    fn mode_words() {
        assert_eq!(parse(None), Mode::Off);
        assert_eq!(parse(Some(" 1 ")), Mode::Series);
        assert_eq!(parse(Some("ON")), Mode::Series);
        assert_eq!(parse(Some("all_fast")), Mode::AllFast);
        assert_eq!(parse(Some("0")), Mode::Off);
        assert_eq!(parse(Some("hash")), Mode::Off);
    }

    /// The coefficients are the series' terms (to the f64 they round to).
    #[test]
    fn the_coefficients_are_the_series() {
        let tau = std::f64::consts::TAU;
        let (mut fact, mut pow) = (1.0f64, 1.0f64);
        for k in 0..9 {
            if k > 0 {
                fact *= ((2 * k - 1) * (2 * k)) as f64;
                pow *= tau * tau;
            }
            let sign = if k % 2 == 0 { 1.0 } else { -1.0 };
            let (c, s) = (sign * pow / fact, sign * pow * tau / (fact * (2 * k + 1) as f64));
            for (got, want) in [(f64::from_bits(COS[k]), c), (f64::from_bits(SIN[k]), s)] {
                assert!(((got - want) / want).abs() < 1e-14, "term {k}: {got} vs {want}");
            }
        }
        assert_eq!(f64::from_bits(SIN[0]), tau);
        assert_eq!(f64::from_bits(COS[0]), 1.0);
    }

    /// Angles of every kind: each f32 of (0, 2] in a stride, near the folds, tiny ones, large
    /// ones, both signs.
    fn angles() -> Vec<f32> {
        let mut out = Vec::new();
        let (lo, hi) = (1.0e-6f32.to_bits(), 2.0f32.to_bits());
        out.extend((lo..=hi).step_by(97).map(f32::from_bits));
        for edge in [0.125f32, 0.25, 0.375, 0.5, 0.75, 1.0] {
            let b = edge.to_bits();
            out.extend((b - 4000..=b + 4000).map(f32::from_bits));
        }
        out.extend((1..3000u32).map(|i| f32::from_bits(0x0080_0000 + i * 0x3_0001)));
        out.extend((0..2000u32).map(|i| 3.0 + i as f32 * 1777.25));
        out.extend([1.0e7f32, 8_388_607.5, 8_388_608.0, 1.0e30, f32::MAX]);
        let negative: Vec<f32> = out.iter().map(|&a| -a).collect();
        out.extend(negative);
        out
    }

    /// The form gives the nearest f32 to the sine and cosine of the angle in turns: the
    /// reference's bits, angle for angle.
    #[test]
    fn the_form_matches_the_reference_bit_for_bit() {
        let mut checked = 0usize;
        for cosine in [false, true] {
            for x in angles() {
                let (got, want) = (model(x, cosine), reference::turns_fixed(x, cosine));
                assert_eq!(got.to_bits(), want.to_bits(), "{} of {x:e} ({:#010x})", if cosine { "cos" } else { "sin" }, x.to_bits());
                checked += 1;
            }
        }
        assert!(checked > 100_000, "{checked}");
    }

    /// As the hardware: exact zeros and ones at the folds, the sign of a zero sine kept,
    /// a tiny angle counted as 0, NaN for infinities and NaN.
    #[test]
    fn the_hardware_cases() {
        let bits = |x: f32, cosine| model(x, cosine).to_bits();
        assert_eq!(bits(0.5, false), 0, "sin of a half turn: +0");
        assert_eq!(bits(-0.5, false), 0, "+0 for -0.5 too");
        assert_eq!(bits(0.25, true), 0, "cos of a quarter turn: +0");
        assert_eq!(bits(-0.25, true), 0);
        assert_eq!(model(0.25, false), 1.0);
        assert_eq!(model(-0.25, false), -1.0);
        assert_eq!(model(0.5, true), -1.0);
        assert_eq!(model(3.0, true), 1.0);
        assert_eq!(bits(-0.0, false), (-0.0f32).to_bits(), "the sine of -0 is -0");
        assert_eq!(bits(3.0, false), 0, "a whole turn: +0");
        assert_eq!(bits(f32::from_bits(0x8000_0001), false), 0, "a denormal angle counts as 0");
        assert_eq!(model(f32::from_bits(1), true), 1.0);
        assert_eq!(model(1.0 / 12.0, false), 0.5);
        for x in [f32::INFINITY, f32::NEG_INFINITY, f32::NAN] {
            assert!(model(x, false).is_nan() && model(x, true).is_nan());
        }
    }
}
