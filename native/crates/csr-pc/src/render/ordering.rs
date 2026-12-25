//! Barriers around a few of the title's programs whose output it reads without one: the console's caches and queues order them by themselves,
//! a PC's card does not. Only order is added: nothing is left out, and the picture is the same.
//!
//! * `a1f6cdf8874960a9` (distance window emissive culling) writes a list and the draw arguments a later indirect draw reads: a barrier after it,
//!   on every card.
//! * `214cae4f6e1ef745` (the exposure histogram's sums) reads what the dispatch before wrote: a barrier in front of it, on every card.
//! * `3592426e3e9142d8` (the primary visibility-buffer gather) and `b58eb3ca6ee46427` (its twin) read and write the same buffers as the passes
//!   around them: a barrier before and after, on AMD cards, where the device was lost on the way into the world without them.
//!
//! `HUSTLER_ORDER_FIXES=0` takes all of them away; `HUSTLER_RT_GATHER_BARRIER=1` puts the gathers' on any card, `=0` on none. Read once.
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

/// The programs, their barriers (before, after), and whether those are for AMD cards only.
const ORDERED: [(u64, bool, bool, bool); 4] = [
    (0xa1f6_cdf8_8749_60a9, false, true, false),
    (0x214c_ae4f_6e1e_f745, true, false, false),
    (0x3592_426e_3e91_42d8, true, true, true),
    (0xb58e_b3ca_6ee4_6427, true, true, true),
];

/// How many barriers were put, by program.
static PUT: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];

#[derive(Clone, Copy, Debug, PartialEq)]
struct Asked {
    all: bool,
    gathers: Option<bool>,
}

fn said(name: &str) -> Option<bool> {
    let v = std::env::var(name).ok()?;
    match v.trim() {
        "0" => Some(false),
        v if v.eq_ignore_ascii_case("off") => Some(false),
        "1" => Some(true),
        v if v.eq_ignore_ascii_case("on") => Some(true),
        _ => None,
    }
}

fn asked() -> Asked {
    static ASKED: OnceLock<Asked> = OnceLock::new();
    *ASKED.get_or_init(|| {
        let a = Asked { all: said("HUSTLER_ORDER_FIXES") != Some(false), gathers: said("HUSTLER_RT_GATHER_BARRIER") };
        tracing::info!("PC renderer: barriers around programs the title does not order: {a:?} (HUSTLER_ORDER_FIXES, HUSTLER_RT_GATHER_BARRIER)");
        a
    })
}

fn around_with(hash: u64, amd: bool, a: Asked) -> (bool, bool) {
    if !a.all {
        return (false, false);
    }
    match ORDERED.iter().find(|o| o.0 == hash) {
        Some(&(_, before, after, amd_only)) if amd_only => {
            let on = a.gathers.unwrap_or(amd);
            (before && on, after && on)
        }
        Some(&(_, before, after, _)) => (before, after),
        None => (false, false),
    }
}

/// Whether a dispatch of the compute program `hash` wants a barrier in front of it, and one behind it.
pub(super) fn around(hash: Option<u64>) -> (bool, bool) {
    let Some(hash) = hash else { return (false, false) };
    if !ORDERED.iter().any(|o| o.0 == hash) {
        return (false, false);
    }
    let both = around_with(hash, super::card::amd(), asked());
    if both != (false, false)
        && let Some(i) = ORDERED.iter().position(|o| o.0 == hash)
        && PUT[i].fetch_add(1, Relaxed) == 0
    {
        tracing::info!("PC renderer: barriers around {hash:016x} (before {}, after {}), as the title has none there", both.0, both.1);
    }
    both
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_programs_the_title_does_not_order_get_their_barriers() {
        let on = Asked { all: true, gathers: None };
        assert_eq!(around_with(0xa1f6cdf8874960a9, false, on), (false, true));
        assert_eq!(around_with(0x214cae4f6e1ef745, false, on), (true, false));
        // The gathers: on AMD only, unless asked.
        assert_eq!(around_with(0x3592426e3e9142d8, true, on), (true, true));
        assert_eq!(around_with(0xb58eb3ca6ee46427, false, on), (false, false));
        assert_eq!(around_with(0xb58eb3ca6ee46427, false, Asked { gathers: Some(true), ..on }), (true, true));
        assert_eq!(around_with(0x3592426e3e9142d8, true, Asked { gathers: Some(false), ..on }), (false, false));
        assert_eq!(around_with(0x1234, true, on), (false, false));
        // All off.
        let off = Asked { all: false, gathers: Some(true) };
        assert!(ORDERED.iter().all(|o| around_with(o.0, true, off) == (false, false)));
    }
}
