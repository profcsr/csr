//! Radial response for the pads' sticks in play (settings.ini `left_stick_sensitivity`, `left_stick_curve`, `right_stick_sensitivity` and
//! `right_stick_curve`). Scaling the reach keeps the direction, diagonals past the unit circle too. The title's menus, the map and the
//! wheels get the stick as it comes: they need its full travel. Keyboard and mouse are not shaped.
//!
//! At the defaults (100%, linear) the pad passes as it came, and nothing is looked up.
//!
//! From larpcity/larp (`gameinput/sticks.rs`, after vodka 0.7.7, skuza-oss/vodka, GPL-3.0-or-later).

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};

use crate::pad::PadState;

/// Which stick.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stick {
    Left,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Response {
    sensitivity: f32,
    quadratic: bool,
}

impl Response {
    /// The stick as it comes.
    const PLAIN: Self = Self { sensitivity: 1.0, quadratic: false };

    /// A stick at (`x`, `y`) through this response. Most pads reach past a distance of 1 on the diagonals: that distance is then the full
    /// push, so the plain curve and the quadratic one agree there too.
    fn shape(self, x: f32, y: f32) -> (f32, f32) {
        if self == Self::PLAIN {
            return (x, y);
        }
        let reach = x.hypot(y);
        if reach == 0.0 || !reach.is_finite() {
            return (x, y);
        }
        let pushed = reach.min(1.0);
        let eased = if self.quadratic { pushed * pushed } else { pushed };
        let scale = (eased * self.sensitivity).min(1.0) / pushed;
        (x * scale, y * scale)
    }
}

/// One stick's settings as the menu leaves them.
struct Setting {
    percent: AtomicU32,
    quadratic: AtomicBool,
}

impl Setting {
    const fn new() -> Self {
        Self { percent: AtomicU32::new(100), quadratic: AtomicBool::new(false) }
    }

    fn set_sensitivity(&self, factor: f64) {
        let factor = if factor.is_finite() { factor.clamp(0.1, 3.0) } else { 1.0 };
        self.percent.store((factor * 100.0).round() as u32, Relaxed);
    }

    fn response(&self) -> Response {
        Response { sensitivity: self.percent.load(Relaxed) as f32 / 100.0, quadratic: self.quadratic.load(Relaxed) }
    }
}

static LEFT: Setting = Setting::new();
static RIGHT: Setting = Setting::new();

fn setting(stick: Stick) -> &'static Setting {
    match stick {
        Stick::Left => &LEFT,
        Stick::Right => &RIGHT,
    }
}

/// How far a full push of `stick` reaches; 1 leaves it as it comes.
pub fn set_sensitivity(stick: Stick, factor: f64) {
    setting(stick).set_sensitivity(factor);
}

/// Whether `stick` moves less near its rest.
pub fn set_quadratic(stick: Stick, on: bool) {
    setting(stick).quadratic.store(on, Relaxed);
}

/// The dead zone of both sticks, in hundredths of a full push (0: the title's own only). csr: settings.ini `stick_dead_zone`.
static DEAD_ZONE: AtomicU32 = AtomicU32::new(0);
/// The widest dead zone offered.
const DEAD_ZONE_MOST: f64 = 0.30;

/// Reads a stick as at rest until it is `fraction` (0 to 0.3) of a full push away from it: a worn stick that drifts stops moving the
/// game. 0 leaves the sticks as they come.
pub fn set_dead_zone(fraction: f64) {
    DEAD_ZONE.store(hundredths(fraction), Relaxed);
}

fn hundredths(fraction: f64) -> u32 {
    let fraction = if fraction.is_finite() { fraction.clamp(0.0, DEAD_ZONE_MOST) } else { 0.0 };
    (fraction * 100.0).round() as u32
}

/// A stick inside `dead` (0 to 1) at rest; outside it scaled so the edge of the dead zone is 0 and the rim stays where it was (each axis
/// kept within -1 to 1, so a square gate's corners still reach both edges). From larp (`gameinput/padcfg.rs`, after jaxe's fork,
/// GPL-3.0-or-later), with its test.
fn past_dead_zone(x: f32, y: f32, dead: f32) -> (f32, f32) {
    let m = x.hypot(y);
    if m.is_nan() || m <= dead {
        return (0.0, 0.0);
    }
    let k = (m - dead) / (1.0 - dead) / m;
    ((x * k).clamp(-1.0, 1.0), (y * k).clamp(-1.0, 1.0))
}

/// The pads' state for the game with each stick past the dead zone (everywhere: a drifting stick moves menus too), then through its
/// response while `in_play` says the title is in play (asked only when a response is set).
pub(crate) fn shaped(pad: PadState, in_play: impl FnOnce() -> bool) -> PadState {
    with(past_dead_zones(pad, DEAD_ZONE.load(Relaxed)), LEFT.response(), RIGHT.response(), in_play)
}

/// Both sticks of `pad` past a dead zone of `dead` hundredths (0: as they come).
fn past_dead_zones(mut pad: PadState, dead: u32) -> PadState {
    if dead > 0 {
        let dead = dead as f32 / 100.0;
        (pad.left_x, pad.left_y) = past_dead_zone(pad.left_x, pad.left_y, dead);
        (pad.right_x, pad.right_y) = past_dead_zone(pad.right_x, pad.right_y, dead);
    }
    pad
}

fn with(mut pad: PadState, left: Response, right: Response, in_play: impl FnOnce() -> bool) -> PadState {
    if (left, right) == (Response::PLAIN, Response::PLAIN) || !in_play() {
        return pad;
    }
    (pad.left_x, pad.left_y) = left.shape(pad.left_x, pad.left_y);
    (pad.right_x, pad.right_y) = right.shape(pad.right_x, pad.right_y);
    pad
}

/// In the world, with none of the title's menus, its map or a wheel open.
pub(crate) fn in_play() -> bool {
    crate::mouselook::ui_mode() == crate::menumouse::UiMode::None
        && crate::mouselook::menu_or_paused().is_none()
        && !crate::mouselook::radial_wheel_active()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dead_zone_keeps_the_rim() {
        assert_eq!(past_dead_zone(0.05, 0.0, 0.1), (0.0, 0.0));
        assert_eq!(past_dead_zone(0.1, 0.0, 0.1), (0.0, 0.0));
        assert_eq!(past_dead_zone(0.0, 0.0, 0.1), (0.0, 0.0));
        assert_eq!(past_dead_zone(f32::NAN, 0.0, 0.1), (0.0, 0.0));
        let (x, y) = past_dead_zone(1.0, 0.0, 0.1);
        assert!((x - 1.0).abs() < 1e-6 && y == 0.0, "the rim stays");
        let (x, _) = past_dead_zone(-0.55, 0.0, 0.1);
        assert!((x + 0.5).abs() < 1e-6, "half way past the zone is half way");
        let (x, y) = past_dead_zone(0.3, 0.4, 0.1);
        assert!((x.hypot(y) - 4.0 / 9.0).abs() < 1e-6 && (y / x - 4.0 / 3.0).abs() < 1e-5, "the direction kept");
        let (x, y) = past_dead_zone(1.0, 1.0, 0.3);
        assert!(x <= 1.0 && y <= 1.0 && x > 0.9 && y > 0.9, "a square gate's corner");
        let (x, y) = past_dead_zone(-1.0, -1.0, 0.3);
        assert!(x >= -1.0 && y >= -1.0);
    }

    #[test]
    fn the_dead_zone_is_offered_from_off_to_thirty_percent() {
        assert_eq!((hundredths(0.5), hundredths(f64::NAN), hundredths(-1.0), hundredths(0.1)), (30, 0, 0, 10));
        let drift = PadState { left_x: 0.08, right_y: -0.05, ..PadState::default() };
        assert_eq!(past_dead_zones(drift, 10), PadState::default());
        assert_eq!(past_dead_zones(drift, 0), drift, "off: as it comes");
    }

    const QUADRATIC: Response = Response { quadratic: true, ..Response::PLAIN };

    fn strong(sensitivity: f32) -> Response {
        Response { sensitivity, ..Response::PLAIN }
    }

    fn near(a: (f32, f32), b: (f32, f32)) {
        assert!((a.0 - b.0).abs() < 1e-5 && (a.1 - b.1).abs() < 1e-5, "{a:?} {b:?}");
    }

    #[test]
    fn the_defaults_pass_every_reading_through_unchanged() {
        assert_eq!(Setting::new().response(), Response::PLAIN);
        for (x, y) in [(0.0, 0.0), (0.013, -0.2), (1.0, 1.0), (-0.7071, 0.7072), (f32::NAN, 0.1)] {
            let (a, b) = Response::PLAIN.shape(x, y);
            assert_eq!((a.to_bits(), b.to_bits()), (x.to_bits(), y.to_bits()));
        }
    }

    #[test]
    fn the_quadratic_curve_eases_small_moves_and_keeps_the_full_push() {
        near(QUADRATIC.shape(0.5, 0.0), (0.25, 0.0));
        near(QUADRATIC.shape(0.0, -0.1), (0.0, -0.01));
        near(QUADRATIC.shape(-1.0, 0.0), (-1.0, 0.0));
        near(QUADRATIC.shape(0.9, 0.9), (0.9, 0.9));
        assert_eq!(QUADRATIC.shape(0.0, 0.0), (0.0, 0.0));
    }

    #[test]
    fn sensitivity_scales_the_push_and_stops_at_the_sticks_own_reach() {
        near(strong(0.5).shape(1.0, 0.0), (0.5, 0.0));
        near(strong(1.5).shape(0.4, 0.2), (0.6, 0.3));
        near(strong(2.0).shape(0.8, 0.0), (1.0, 0.0));
        near(strong(2.0).shape(0.9, -0.9), (0.9, -0.9));
        near(Response { sensitivity: 2.0, quadratic: true }.shape(0.5, 0.0), (0.5, 0.0));
    }

    #[test]
    fn every_response_keeps_direction_order_and_range() {
        for quadratic in [false, true] {
            for sensitivity in [0.25, 0.5, 0.6, 0.7, 0.8, 0.9, 1.0, 1.1, 1.25, 1.5] {
                let r = Response { sensitivity, quadratic };
                for degrees in (0..360).step_by(15) {
                    let (sin, cos) = (degrees as f32).to_radians().sin_cos();
                    let most = 1.0 / sin.abs().max(cos.abs());
                    let mut last = 0.0;
                    for step in 0..=100 {
                        let reach = most * step as f32 / 100.0;
                        let (x, y) = r.shape(cos * reach, sin * reach);
                        assert!(x.abs() <= 1.0001 && y.abs() <= 1.0001, "{r:?} {degrees} {reach}: {x} {y}");
                        assert!((x * sin - y * cos).abs() < 1e-4, "{r:?} turned at {degrees}");
                        let out = x * cos + y * sin;
                        assert!(out + 1e-5 >= last, "{r:?} fell back at {degrees} {reach}");
                        last = out;
                    }
                }
            }
        }
    }

    #[test]
    fn each_stick_has_its_own_response_the_rest_of_the_pad_is_left_alone_and_menus_get_it_as_it_comes() {
        let pad = PadState { buttons: 0x1234, left_trigger: 0.3, right_trigger: 0.6, left_x: 0.5, left_y: 0.0, right_x: 0.0, right_y: 0.5 };
        assert_eq!(with(pad, Response::PLAIN, QUADRATIC, || true), PadState { right_y: 0.25, ..pad });
        assert_eq!(with(pad, strong(0.5), Response::PLAIN, || true), PadState { left_x: 0.25, ..pad });
        assert_eq!(with(pad, strong(0.25), QUADRATIC, || false), pad);
        // Nothing is looked up for players who leave the defaults.
        with(pad, Response::PLAIN, Response::PLAIN, || unreachable!());
        let s = Setting::new();
        s.set_sensitivity(1.25);
        assert_eq!(s.response(), strong(1.25));
        s.set_sensitivity(f64::NAN);
        assert_eq!(s.response(), Response::PLAIN);
    }
}
