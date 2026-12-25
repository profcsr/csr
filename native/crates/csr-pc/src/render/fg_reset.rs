//! Frame generation is not told of the title's temporal resets that are no cut of the camera (`LARP_FG_RESET_GUARD=1`, off by default).
//!
//! The title asks its upscaler for a reset of its history now and then where the camera did not jump (while driving, among others). Handed on,
//! it makes the frame generator drop its history too, and the picture doubles for a frame. With the guard a reset reaches the generator only
//! where a cut is not ruled out: no camera before, or one since then that moved 25 units or more, turned 45 degrees or more, or changed its
//! angle of view by a quarter or more. The upscaler itself is told as before.
//!
//! From larp 155x (`crates/larp-gpu/src/dlssfg.rs` `kept_reset`, `handed_reset`), after mothercore a6c4bc1f74 (GPL-3.0-or-later; mothercore's
//! cut is 2.5 m, which would take fast driving for one).
use std::sync::{Mutex, OnceLock, PoisonError};

use super::generate::View;

fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let on = std::env::var("LARP_FG_RESET_GUARD").is_ok_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "on" | "true" | "yes"));
        if on {
            tracing::info!("frame generation: a title reset that is no cut of the camera is not handed on (LARP_FG_RESET_GUARD)");
        }
        on
    })
}

/// Whether the camera jumped from `a` to `b`.
fn cut(a: &View, b: &View) -> bool {
    let at = |v: &View| [v.to_world[3][0], v.to_world[3][1], v.to_world[3][2]];
    let (p, q) = (at(a), at(b));
    let moved = ((p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2) + (p[2] - q[2]).powi(2)).sqrt();
    // (The forward axes' angle; each row is of length one.)
    let forward = |v: &View| [v.to_world[2][0], v.to_world[2][1], v.to_world[2][2]];
    let (f, g) = (forward(a), forward(b));
    let turned = (f[0] * g[0] + f[1] * g[1] + f[2] * g[2]).clamp(-1.0, 1.0).acos().to_degrees();
    let zoomed = (f64::from(a.fov) - f64::from(b.fov)).abs() >= 0.25 * f64::from(a.fov.max(b.fov));
    moved >= 25.0 || turned >= 45.0 || zoomed
}

/// The reset a frame asked for (`asked`) with the camera it was seen by (`now`), against the frame before (`before`): what the generator is
/// told, guarded.
fn kept(asked: bool, before: Option<&View>, now: Option<&View>) -> bool {
    match (before, now) {
        (Some(a), Some(b)) => asked && cut(a, b),
        _ => asked,
    }
}

/// What a frame's generated pictures are told of the reset the title asked for (`asked`), as the guard has it; the camera is kept for the next.
pub(super) fn reset(asked: bool, now: Option<&View>) -> bool {
    if !on() {
        return asked;
    }
    static LAST: Mutex<Option<View>> = Mutex::new(None);
    let before = std::mem::replace(&mut *LAST.lock().unwrap_or_else(PoisonError::into_inner), now.copied());
    kept(asked, before.as_ref(), now)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A camera at `at`, turned `yaw` radians about the upright axis (`pitch` unused but for the shape of the call).
    fn view(at: [f64; 3], yaw: f64, _pitch: f64) -> View {
        let (s, c) = yaw.sin_cos();
        View {
            to_world: [[c, s, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [s, -c, 0.0, 0.0], [at[0], at[1], at[2], 1.0]],
            from_world: [[0.0; 4]; 4],
            to_clip: [[0.0; 4]; 4],
            from_clip: [[0.0; 4]; 4],
            near: 0.1,
            far: 1000.0,
            fov: 1.0,
            aspect: 16.0 / 9.0,
        }
    }

    #[test]
    fn only_a_cut_of_the_camera_is_handed_on() {
        let here = view([0.0; 3], 0.0, 0.0);
        assert!(!kept(false, Some(&here), Some(&here)), "none asked");
        assert!(!kept(true, Some(&here), Some(&view([3.0, 0.0, 0.0], 0.1, 0.0))), "driving on");
        assert!(kept(true, Some(&here), Some(&view([30.0, 0.0, 0.0], 0.0, 0.0))), "moved far");
        assert!(kept(true, Some(&here), Some(&view([0.0; 3], 1.0, 0.0))), "turned far");
        let mut wide = here;
        wide.fov *= 1.5;
        assert!(kept(true, Some(&here), Some(&wide)), "another angle of view");
        assert!(kept(true, None, Some(&here)) && kept(true, Some(&here), None), "nothing to compare with");
    }
}
