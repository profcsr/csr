//! The gameplay camera's field of view for each of four views: the rows `fov_third_on_foot`, `fov_third_vehicle`, `fov_first_on_foot` and
//! `fov_first_vehicle` (each the title's own unless chosen).
//!
//! The title keeps the frame of the camera it renders (a matrix, then at `+0x50` the vertical field of view in degrees), copies it each tick
//! and makes the main viewport from the copy: the one call that does that (+0x4a24896 into +0x874e80) is redirected and the copy's field of
//! view widened. The projection, culling, the upscaler's and frame generation's camera all follow from the viewport, and the title's own frame
//! is not written, so nothing compounds. Cutscenes and cinematic cameras are left alone.
//!
//! A value chosen is the horizontal field of view at 16:9 that the title's normal view ([`TITLE_VERTICAL`]) becomes; other views are widened
//! by the same factor on the tangent of the half angle, less the more the title has zoomed in (none from [`ZOOM_VERTICAL`] down: a scope). A
//! choice never narrows the title's view. Where the row `first_person_fov` is set ([`super::view_angle`]), it has the first-person views and
//! the two first-person rows here stand aside.
//!
//! From larp 155x (`crates/larp-hle/src/fov.rs`, GPL-3.0-or-later).
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::Instant;

use csr_input::Seat;
use csr_loader::callhook::{self, Regs};

/// `call +0x874e80`: the viewport made from a camera frame (`rcx` the viewport, `rdx` the frame).
const VIEWPORT_CALL: usize = 0x04a2_4896;
const VIEWPORT_FROM_FRAME: usize = 0x0087_4e80;
/// The vertical field of view in a camera frame, degrees (`f32`).
const FRAME_FOV: usize = 0x50;

/// The title's normal gameplay field of view, vertical degrees: third person on foot (49.6 read in play). First person reads about 54 on foot
/// and 43 in a vehicle, so a value chosen comes out wider or narrower there.
const TITLE_VERTICAL: f32 = 50.0;
/// At and below this the title is zoomed in: not widened.
const ZOOM_VERTICAL: f32 = 20.0;
/// No view is made wider than this, vertical degrees.
const WIDEST_VERTICAL: f32 = 130.0;
/// The time constant of the change from one view's factor to another's.
const EASE_SECONDS: f32 = 0.15;

/// One of the four views, by its place in the rows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum View {
    ThirdOnFoot,
    ThirdVehicle,
    FirstOnFoot,
    FirstVehicle,
}

impl View {
    pub const ALL: [View; 4] = [View::ThirdOnFoot, View::ThirdVehicle, View::FirstOnFoot, View::FirstVehicle];

    fn first_person(self) -> bool {
        matches!(self, View::FirstOnFoot | View::FirstVehicle)
    }
}

/// The horizontal degrees chosen for each view, `f32` bits; 0 the title's.
static CHOSEN: [AtomicU32; 4] = [const { AtomicU32::new(0) }; 4];

/// The row's value for a view (by its place in [`View::ALL`]); none: the title's.
pub fn set(view: usize, horizontal: Option<f32>) {
    if let Some(chosen) = CHOSEN.get(view) {
        chosen.store(horizontal.filter(|h| h.is_finite() && *h > 0.0).map_or(0, f32::to_bits), Ordering::Release);
    }
}

/// The factor on the tangent of the half angle that makes the title's normal view `horizontal` degrees wide at 16:9; at least 1.
fn factor_of(horizontal: f32) -> f32 {
    if horizontal <= 0.0 {
        return 1.0;
    }
    let wanted = (horizontal.to_radians() / 2.0).tan() * 9.0 / 16.0;
    (wanted / (TITLE_VERTICAL.to_radians() / 2.0).tan()).max(1.0)
}

/// The title's vertical `fov` widened by `factor`.
fn widened(fov: f32, factor: f32) -> f32 {
    if factor <= 1.0 || !(1.0..WIDEST_VERTICAL).contains(&fov) {
        return fov;
    }
    let weight = ((fov - ZOOM_VERTICAL) / (TITLE_VERTICAL - ZOOM_VERTICAL)).clamp(0.0, 1.0);
    if weight == 0.0 {
        return fov;
    }
    let factor = 1.0 + (factor - 1.0) * weight;
    let wide = 2.0 * ((fov.to_radians() / 2.0).tan() * factor).atan();
    wide.to_degrees().min(WIDEST_VERTICAL)
}

fn view_of(first_person: bool, seat: Seat) -> View {
    match (first_person, seat != Seat::None) {
        (false, false) => View::ThirdOnFoot,
        (false, true) => View::ThirdVehicle,
        (true, false) => View::FirstOnFoot,
        (true, true) => View::FirstVehicle,
    }
}

/// The factor wanted for a view: its row's, none where `first_person_fov` has it.
fn wanted(view: View, first_person_fov: bool) -> f32 {
    if view.first_person() && first_person_fov {
        return 1.0;
    }
    factor_of(f32::from_bits(CHOSEN[view as usize].load(Ordering::Acquire)))
}

struct Eased {
    /// The view in play last seen, held while a menu or pause is up.
    view: Option<View>,
    factor: f32,
    at: Option<Instant>,
}

impl Eased {
    /// The factor for this tick: eased from one view to another, at once into and out of a camera that is not ours (a cut).
    fn step(&mut self, view: Option<View>, wanted: f32, seconds: f32) -> f32 {
        let cut = self.view.is_none() || view.is_none();
        self.view = view;
        let part = if cut { 1.0 } else { 1.0 - (-seconds / EASE_SECONDS).exp() };
        self.factor += (wanted - self.factor) * part;
        if (self.factor - wanted).abs() < 0.001 {
            self.factor = wanted;
        }
        self.factor
    }
}

static EASED: Mutex<Eased> = Mutex::new(Eased { view: None, factor: 1.0, at: None });

/// The view the title renders now; none for a cutscene or cinematic camera.
fn current_view(held: Option<View>) -> Option<View> {
    if !csr_input::in_world() {
        return held;
    }
    if csr_input::is_cinematic_camera_active() {
        return None;
    }
    Some(view_of(super::first_person::on(), csr_input::seat()))
}

fn adjusted(fov: f32) -> f32 {
    let mut eased = EASED.lock().unwrap_or_else(PoisonError::into_inner);
    let view = current_view(eased.view);
    let factor = view.map_or(1.0, |v| wanted(v, super::view_angle::asked()));
    let now = Instant::now();
    let seconds = eased.at.replace(now).map_or(0.0, |was| now.duration_since(was).as_secs_f32());
    let factor = eased.step(view, factor, seconds);
    widened(fov, factor)
}

/// Before the viewport is made: the camera frame's field of view widened.
unsafe extern "C" fn making_viewport(regs: *mut Regs) {
    if CHOSEN.iter().all(|c| c.load(Ordering::Relaxed) == 0) && EASED.lock().unwrap_or_else(PoisonError::into_inner).factor == 1.0 {
        return;
    }
    // SAFETY: callhook's saved registers.
    let frame = unsafe { (*regs).rdx } as usize;
    if frame == 0 {
        return;
    }
    let at = (frame + FRAME_FOV) as *mut f32;
    // SAFETY: the call's second argument, the title's own copy of the camera frame.
    let fov = unsafe { at.read_unaligned() };
    if let Ok(made) = std::panic::catch_unwind(|| adjusted(fov))
        && made != fov
    {
        // SAFETY: as above.
        unsafe { at.write_unaligned(made) };
    }
}

/// Redirects the call that makes the main viewport; a warning and no FOV rows if it cannot.
///
/// # Safety
/// See [`super::install`].
pub(super) unsafe fn install(base: usize) {
    // SAFETY: by contract; the call's bytes and target are checked first.
    match unsafe { callhook::redirect_call(base + VIEWPORT_CALL, base + VIEWPORT_FROM_FRAME, making_viewport) } {
        Ok(()) => {}
        Err(e) => tracing::warn!("the engine: the four views' FOV at +{VIEWPORT_CALL:#x}: {e}; their rows do nothing"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn horizontal_at_16_by_9(vertical: f32) -> f32 {
        (2.0 * ((vertical.to_radians() / 2.0).tan() * 16.0 / 9.0).atan()).to_degrees()
    }

    #[test]
    fn the_titles_normal_view_becomes_the_width_chosen() {
        for chosen in [80.0, 100.0, 120.0] {
            let made = widened(TITLE_VERTICAL, factor_of(chosen));
            assert!((horizontal_at_16_by_9(made) - chosen).abs() < 0.01, "{chosen}: {made}");
        }
    }

    #[test]
    fn the_titles_view_is_untouched_by_default_and_never_narrowed() {
        assert_eq!(widened(TITLE_VERTICAL, factor_of(0.0)), TITLE_VERTICAL);
        assert_eq!(widened(TITLE_VERTICAL, factor_of(60.0)), TITLE_VERTICAL);
    }

    #[test]
    fn a_zoomed_view_is_widened_less_and_a_scope_not_at_all() {
        let factor = factor_of(120.0);
        assert_eq!(widened(ZOOM_VERTICAL, factor), ZOOM_VERTICAL);
        assert_eq!(widened(8.0, factor), 8.0);
        let aiming = widened(35.0, factor);
        assert!(aiming > 35.0 && aiming < widened(TITLE_VERTICAL, factor), "{aiming}");
        assert!(widened(100.0, factor) <= WIDEST_VERTICAL);
    }

    #[test]
    fn the_factor_eases_between_views_and_cuts_to_a_cutscene() {
        let mut eased = Eased { view: None, factor: 1.0, at: None };
        assert_eq!(eased.step(Some(View::ThirdOnFoot), 1.5, 0.0), 1.5);
        let next = eased.step(Some(View::ThirdVehicle), 2.0, 0.016);
        assert!(next > 1.5 && next < 2.0, "{next}");
        assert_eq!(eased.step(None, 1.0, 0.016), 1.0);
    }

    #[test]
    fn each_view_has_its_own_row_and_first_person_fov_has_the_first_person_ones() {
        assert_eq!(view_of(false, Seat::None), View::ThirdOnFoot);
        assert_eq!(view_of(false, Seat::Passenger), View::ThirdVehicle);
        assert_eq!(view_of(true, Seat::None), View::FirstOnFoot);
        assert_eq!(view_of(true, Seat::AircraftPilot), View::FirstVehicle);
        assert_eq!(View::ALL.map(|v| v as usize), [0, 1, 2, 3]);
        set(2, Some(110.0));
        assert!(wanted(View::FirstOnFoot, false) > 1.0);
        assert_eq!(wanted(View::FirstOnFoot, true), 1.0);
        assert_eq!(wanted(View::ThirdOnFoot, true), 1.0, "not chosen");
        set(2, None);
        assert_eq!(wanted(View::FirstOnFoot, false), 1.0);
    }
}
