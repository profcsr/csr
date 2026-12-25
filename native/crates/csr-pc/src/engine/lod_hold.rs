//! The title's world LOD scale held at what the player chose (`object_detail_distance`, directly or through `draw_distance`).
//!
//! The settings' apply gives the title the value, and the title keeps it in a global (an `f32` at +0xa15e200) that its per-frame consumer
//! divides by. Two of its own stores put other values there afterwards: its LOD start-up stores 1.0 (`vmovups [+0xa15e200], xmm0` at
//! +0x1df504d) and a subsystem's start 0.0 (a 32-byte `vmovups` at +0x5c7c855), so a chosen distance was lost, and 0.0 is worse than 1.0.
//! Once a frame (when the title asks whether its settings want something done) the chosen value is put back where it was replaced.
//! Nothing is touched while nothing is chosen, and an equal value is not written again.
//!
//! From larp 155x (`crates/larp-hle/src/settings.rs` `lod_scale_once`, GPL-3.0-or-later); the places and globals are ToLIManl/VIctory-Hydra's
//! (ecbd78be7, "Stage 14").
use std::sync::atomic::{AtomicU8, AtomicU32, AtomicUsize, Ordering::*};

/// The world LOD scale (`f32`).
const SCALE: usize = 0x0a15_e200;

static AT: AtomicUsize = AtomicUsize::new(0);
/// What is held, `f32` bits; 0: nothing.
static WANT: AtomicU32 = AtomicU32::new(0);
static SAID: AtomicU8 = AtomicU8::new(0);

/// Where the global is, in the title of this build mapped at `base`.
pub(crate) fn install(base: usize) {
    AT.store(base + SCALE, Release);
}

/// The value the player's settings give the title's scale; none: the title's own.
pub(crate) fn want(value: Option<f64>) {
    WANT.store(value.filter(|v| v.is_finite() && *v > 0.0).map_or(0, |v| (v as f32).to_bits()), Relaxed);
}

/// One look at the scale, with its correction: what was found, when it was written.
fn hold(want: u32, at: usize) -> Option<u32> {
    if want == 0 || at == 0 {
        return None;
    }
    // SAFETY: the title's global in its mapped data, an aligned f32 it stores the same width; read and written as its bits.
    let was = unsafe { (at as *const u32).read_volatile() };
    if was == want {
        return None;
    }
    // SAFETY: as above.
    unsafe { (at as *mut u32).write_volatile(want) };
    Some(was)
}

/// Once a frame.
pub(crate) fn once() {
    let want = WANT.load(Relaxed);
    let Some(was) = hold(want, AT.load(Acquire)) else { return };
    // (Sixteen lines a run, then silence.)
    if SAID.fetch_add(1, Relaxed) < 16 {
        tracing::info!("the engine: object detail distance put back to {} (the title had stored {})", f32::from_bits(want), f32::from_bits(was));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_chosen_value_is_put_back_and_only_where_it_was_replaced() {
        let mut scale = 1.0f32.to_bits();
        let at = (&raw mut scale) as usize;
        assert_eq!(hold(0, at), None, "nothing chosen");
        assert_eq!(scale, 1.0f32.to_bits());
        assert_eq!(hold(1.5f32.to_bits(), at), Some(1.0f32.to_bits()));
        assert_eq!(scale, 1.5f32.to_bits());
        assert_eq!(hold(1.5f32.to_bits(), at), None, "already there");
        scale = 0.0f32.to_bits();
        assert_eq!(hold(1.5f32.to_bits(), at), Some(0));
        assert_eq!(f32::from_bits(scale), 1.5);
        assert_eq!(hold(1.5f32.to_bits(), 0), None);
    }

    #[test]
    fn what_is_held() {
        want(Some(2.0));
        assert_eq!(f32::from_bits(WANT.load(Relaxed)), 2.0);
        for none in [None, Some(0.0), Some(-1.0), Some(f64::NAN)] {
            want(none);
            assert_eq!(WANT.load(Relaxed), 0, "{none:?}");
        }
    }
}
