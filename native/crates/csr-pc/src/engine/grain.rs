//! The title's film grain, the row `film_grain` (on: as the title draws it, which is the default).
//!
//! Once a frame the title builds its post-processing settings from the frame's time-of-day values, one `f32` a variable, read at
//! `VALUES + 4 * index` (the call at +0x162dda4 into +0x162ddb0). With the grain off its variable, `postfx_noise` (index 0x28f in the
//! title's table of them at +0x65d9a20), is 0 while that call runs, which is the title's own value where no time of day gives one, and is
//! put back when it returns: nothing else the title does with the value changes, no program is touched, and a change shows at the next frame.
//!
//! From larp 155x (`crates/larp-hle/src/screenfx.rs`, GPL-3.0-or-later), its film-grain part. Not watched in play with the row off.
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::*};

use csr_loader::callhook::{self, Regs};

/// `call +0x162ddb0`: the post-processing settings built.
const BUILD_CALL: usize = 0x0162_dda4;
const BUILDER: usize = 0x0162_ddb0;
/// The frame's values, by the variable's index.
const VALUES: usize = 0x0ab4_8d40;
/// `postfx_noise`.
const NOISE: usize = 0x28f;

static OFF: AtomicBool = AtomicBool::new(false);
static BASE: AtomicUsize = AtomicUsize::new(0);
static STUB: AtomicUsize = AtomicUsize::new(0);

thread_local! {
    /// While the builder runs: where it returns to, and the value to put back.
    static UNDER_WAY: std::cell::Cell<Option<(u64, u32)>> = const { std::cell::Cell::new(None) };
}

/// Whether the player wants the grain.
pub fn keep(kept: bool) {
    OFF.store(!kept, Relaxed);
}

/// What the value is while the builder runs: none, the title's own.
fn while_building(off: bool) -> Option<f32> {
    off.then_some(0.0)
}

unsafe extern "C" fn building(regs: *mut Regs) {
    let (base, stub) = (BASE.load(Acquire), STUB.load(Acquire));
    let Some(value) = while_building(OFF.load(Relaxed)) else { return };
    if base == 0 || stub == 0 {
        return;
    }
    let at = (base + VALUES + 4 * NOISE) as *mut u32;
    // SAFETY: the title's frame values in its data, of this build; the builder's return slot in the saved registers.
    unsafe {
        UNDER_WAY.set(Some(((*regs).ret, at.read())));
        at.write(value.to_bits());
        (*regs).ret = stub as u64;
    }
}

unsafe extern "C" fn built(_rax: u64, back_to: *mut u64) {
    let base = BASE.load(Acquire);
    // (Only a call that `building` took comes here.)
    let Some((back, was)) = UNDER_WAY.take() else { return };
    // SAFETY: as in `building`; the stub's slot for the return address.
    unsafe {
        ((base + VALUES + 4 * NOISE) as *mut u32).write(was);
        *back_to = back;
    }
}

/// Redirects the call that builds the post-processing settings; a warning and no grain row if it cannot.
///
/// # Safety
/// See [`super::install`].
pub(super) unsafe fn install(base: usize) {
    let stub = match callhook::after_stub(built) {
        Ok(stub) => stub,
        Err(e) => {
            tracing::warn!("the engine: film grain: no return stub ({e}); the row does nothing");
            return;
        }
    };
    (BASE.store(base, Release), STUB.store(stub, Release));
    // SAFETY: by contract; the call's bytes and target are checked first.
    match unsafe { callhook::redirect_call(base + BUILD_CALL, base + BUILDER, building) } {
        Ok(()) => {}
        Err(e) => {
            BASE.store(0, Release);
            tracing::warn!("the engine: film grain at +{BUILD_CALL:#x}: {e}; the row does nothing");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_grain_is_nought_only_while_it_is_off() {
        assert_eq!(while_building(false), None);
        assert_eq!(while_building(true), Some(0.0));
    }

    /// The value is put back after the builder, whatever it was.
    #[test]
    fn the_titles_value_comes_back() {
        let mut values = vec![0u32; NOISE + 1];
        values[NOISE] = 0.35f32.to_bits();
        let base = values.as_mut_ptr() as usize - VALUES;
        BASE.store(base, Release);
        STUB.store(0x1234, Release);
        keep(false);
        let mut regs: Regs = unsafe { std::mem::zeroed() };
        regs.ret = 0x5678;
        unsafe { building(&mut regs) };
        assert_eq!((f32::from_bits(values[NOISE]), regs.ret), (0.0, 0x1234));
        let mut back = 0u64;
        unsafe { built(0, &mut back) };
        assert_eq!((f32::from_bits(values[NOISE]), back), (0.35, 0x5678));
        keep(true);
        regs.ret = 0x5678;
        unsafe { building(&mut regs) };
        assert_eq!((f32::from_bits(values[NOISE]), regs.ret), (0.35, 0x5678), "on: nothing is done");
        BASE.store(0, Release);
    }
}
