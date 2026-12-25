//! `LARP_STREAM_SPEED_RULE=soft|off` (opt-in; unset keeps the title's own rule).
//!
//! The title's `tex_stream_band_motion_demote_q` stops a texture's band from
//! RISING above a driving speed (about 28): large and side objects stay at
//! band 1 or 2, small ones at 0. `off` never limits a rising band; `soft`
//! allows band 2 (3 for large objects) while the card and the read queue are
//! healthy, and never undoes an upgrade already made. The motion threshold is
//! shared with other streaming policies and stays untouched. Port of VODKA
//! v0.9.1 (8eb5f97, 2f42b8c; speed-limit idea credited there to Jarvis-69 and
//! the bogdy fork), as larp has it (`apps/larp/src/stream_speed.rs`, larp-amd
//! picks155x, GPL-3.0-or-later), with its tests; its health gauges are the
//! title's stream pressure byte and the pool against its budget (larp also
//! waited for no read queued; csr's reads have their own lanes).
//! Changes what is resident at speed (more detail, more load while driving):
//! picture-changing, so opt-in and off by default.

use std::sync::OnceLock;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Rule {
    Title,
    Soft,
    Off,
}

impl Rule {
    fn parse(value: Option<&str>) -> Self {
        match value.map(str::trim) {
            Some(v) if v.eq_ignore_ascii_case("soft") => Self::Soft,
            Some(v) if v.eq_ignore_ascii_case("off") => Self::Off,
            _ => Self::Title,
        }
    }

    /// Whether the rule has a say: a rising band, at speed.
    fn applies(self, wanted: u8, current: u8, at_speed: impl FnOnce() -> bool) -> bool {
        wanted > current && self != Self::Off && at_speed()
    }

    /// The band to allow for a rising request, `healthy` being a quiet queue
    /// and a card with room.
    fn limit(self, wanted: u8, current: u8, large: bool, side: bool, healthy: bool) -> u8 {
        if self == Self::Soft && healthy {
            return wanted.min(if large { 3 } else { 2 });
        }
        let title = if !large { 0 } else if side { 1 } else { wanted.min(2) };
        // A transient backlog can postpone an upgrade, but must not undo
        // the preceding soft upgrade and force another load on recovery.
        if self == Self::Soft { title.max(current) } else { title }
    }
}

/// `tex_stream_band_motion_demote_q`: `cmp cl, dl; ja +3; mov eax, ecx; ret;
/// cmp byte [rip+disp32], 1` (the vehicle flag, `motion` + 0x1D). Replaced,
/// never run.
const DEMOTE: usize = 0x4FC_AB50;
const DEMOTE_ENTRY: [u8; 14] = [0x38, 0xD1, 0x77, 0x03, 0x89, 0xC8, 0xC3, 0x80, 0x3D, 0xBF, 0xCC, 0x90, 0x04, 0x01];
/// The streaming motion state (+0x10 speed f32, +0x1D vehicle byte, +0x20
/// direction byte, +0x30 threshold f32), the stream pressure byte, and the
/// pool's use and budget (u64 bytes each): `MipCounts` of build 1.0.2.1.
const MOTION: usize = 0x98D_7800;
const PRESSURE: usize = 0x98C_C2A6;
const USED: usize = 0x98D_26D8;
const BUDGET: usize = 0x9C3_E060;

/// The mapped streaming motion state and the health globals, with the rule.
struct State {
    motion: usize,
    pressure: usize,
    used: usize,
    budget: usize,
    rule: Rule,
}

static STATE: OnceLock<State> = OnceLock::new();

/// Whether the vehicle flag is set and the speed has reached the title's threshold.
fn at_speed(motion: usize) -> bool {
    // SAFETY: the exact build's mapped motion globals, naturally aligned.
    unsafe {
        let vehicle = ((motion + 0x1d) as *const u8).read_volatile() == 1;
        vehicle && ((motion + 0x10) as *const f32).read_volatile() >= ((motion + 0x30) as *const f32).read_volatile()
    }
}

fn healthy(s: &State) -> bool {
    // SAFETY: the exact build's mapped streaming globals (`MipCounts`).
    let (starved, used, budget) = unsafe {
        (
            (s.pressure as *const u8).read_volatile(),
            (s.used as *const u64).read_volatile(),
            (s.budget as *const u64).read_volatile(),
        )
    };
    starved == 0 && used <= budget
}

extern "system" fn choose(wanted: u8, current: u8, object: usize) -> u32 {
    let Some(s) = STATE.get() else { return u32::from(wanted) };
    if !s.rule.applies(wanted, current, || at_speed(s.motion)) {
        return u32::from(wanted);
    }
    // SAFETY: callers pass a resolved object or null. The original's
    // unordered comparison takes the large arm for a NaN.
    let large = object != 0 && unsafe {
        let value = ((object + 0xc8) as *const f32).read_unaligned();
        value >= 7.0 || value.is_nan()
    };
    // SAFETY: the mapped motion state's direction flag.
    let side = large && unsafe { ((s.motion + 0x20) as *const u8).read_volatile() != 0 };
    let healthy = s.rule == Rule::Soft && healthy(s);
    u32::from(s.rule.limit(wanted, current, large, side, healthy))
}

/// Places the rule on the build `hash` mapped at `base`, when asked for and the whole function entry matches (else refused and said, the
/// title's rule stays). Before the title runs.
///
/// # Safety
/// The title of build `hash` is mapped at `base`, nothing of it runs yet, and every patch of upstream's is in place.
pub unsafe fn install(hash: &str, base: usize) {
    let rule = Rule::parse(std::env::var("LARP_STREAM_SPEED_RULE").ok().as_deref());
    if rule == Rule::Title {
        return;
    }
    if !hash.to_ascii_lowercase().starts_with(crate::KNOWN_BUILD) {
        tracing::warn!("stream speed: none for this build (LARP_STREAM_SPEED_RULE): the title's rule stays");
        return;
    }
    // The state first: the replacement reads it from its first call.
    let _ = STATE.set(State { motion: base + MOTION, pressure: base + PRESSURE, used: base + USED, budget: base + BUDGET, rule });
    // SAFETY: this exact image, before the title runs; `replace` compares the complete entry before it writes. CL and DL are the bands, R8
    // the object; the band returns in EAX since one caller forwards the full register.
    match unsafe { csr_loader::replace(base + DEMOTE, &DEMOTE_ENTRY, choose as *const () as usize) } {
        Ok(()) => tracing::info!(?rule, "stream speed: a rising texture band is no longer limited by driving speed as the title does (LARP_STREAM_SPEED_RULE)"),
        Err(e) => tracing::warn!("stream speed: not placed: {e}; the title's rule stays"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_entrys_flag_read_is_the_motion_states_vehicle_byte() {
        // `cmp byte [rip+disp32], 1` at +7, 7 bytes long: rip after it plus the displacement.
        let disp = i32::from_le_bytes(DEMOTE_ENTRY[9..13].try_into().unwrap());
        assert_eq!((DEMOTE + 7 + 7).wrapping_add_signed(disp as isize), MOTION + 0x1d);
    }

    #[test]
    fn unset_and_unknown_words_keep_the_title() {
        for value in [None, Some(""), Some("title"), Some("1"), Some("force")] {
            assert_eq!(Rule::parse(value), Rule::Title);
        }
        assert_eq!(Rule::parse(Some(" soft ")), Rule::Soft);
        assert_eq!(Rule::parse(Some("OFF")), Rule::Off);
    }

    #[test]
    fn only_a_rising_band_at_speed_is_ruled() {
        for rule in [Rule::Title, Rule::Soft, Rule::Off] {
            assert!(!rule.applies(2, 3, || unreachable!()));
            assert!(!rule.applies(2, 2, || unreachable!()));
        }
        assert!(!Rule::Off.applies(3, 0, || unreachable!()));
        assert!(!Rule::Soft.applies(3, 0, || false));
        assert!(Rule::Title.applies(3, 0, || true));
    }

    #[test]
    fn soft_relaxes_only_when_healthy_and_never_exceeds_demand_or_undoes_an_upgrade() {
        for (large, side, title, soft) in [(false, false, 0, 2), (true, false, 2, 3), (true, true, 1, 3)] {
            assert_eq!(Rule::Title.limit(3, 0, large, side, true), title);
            assert_eq!(Rule::Soft.limit(3, 0, large, side, true), soft);
            assert_eq!(Rule::Soft.limit(3, 0, large, side, false), title);
            assert_eq!(Rule::Soft.limit(1, 0, large, side, true), 1);
            assert_eq!(Rule::Soft.limit(3, 2, large, side, false), title.max(2));
        }
        assert_eq!(Rule::Title.limit(3, 2, false, false, true), 0);
    }

    #[test]
    fn vehicle_flag_and_inclusive_speed_threshold_are_both_required() {
        let mut state = [0u32; 13];
        let sample = |v: &[u32; 13]| at_speed(v.as_ptr() as usize);
        state[12] = 28f32.to_bits();
        state[4] = 28f32.to_bits();
        assert!(!sample(&state));
        state[7] = 1 << 8;
        assert!(sample(&state));
        state[4] = 27.9f32.to_bits();
        assert!(!sample(&state));
        state[4] = f32::NAN.to_bits();
        assert!(!sample(&state));
    }
}
