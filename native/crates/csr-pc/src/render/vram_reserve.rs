//! csr: on a card of 8 GB or less, Windows is asked to keep the card's memory this process uses resident (DXGI's video memory reservation),
//! so that other programs (a browser, a recorder, an overlay) do not push the game's textures and buffers out to ordinary memory.
//! `LARP_VRAM_RESERVE`: unset = auto (on for a card of its own with less than 9 GiB, off otherwise), `1` on, `0` off.
//!
//! What is asked for is what Windows says it can reserve, or what is reserved already, and never more than the budget it gives this process;
//! once a second at most, again only when that changed by 32 MiB, and after five refusals not again. Nothing the renderer draws, keeps or
//! waits for changes: only Windows' choice of whose memory it moves out first when the card is full. Not on a card that shares the PC's
//! memory. All vendors.
//!
//! Why (Clancy's note): on an 8 GB card a spike past the budget left the frames 30-50% slower until the title was started again, with the use
//! back under the budget; the reservation tells Windows how much of the card the game cannot do without.
//!
//! Lineage: Clancy v2.0.1 (`clancy-gpu` `cardmem.rs`, `CLANCY_VRAM_RESERVE`), as carried by SHADDER v12.0 (`LARP_VRAM_RESERVE`, by shadder6),
//! both GPL-3.0-or-later; there on below 10 GiB, here on 8 GB cards and smaller (csr's rule for low-memory help). The budget is the player's
//! lower limit where there is one (`super::limit`).
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use windows::Win32::Graphics::Direct3D12::{D3D12_FEATURE_ARCHITECTURE, D3D12_FEATURE_DATA_ARCHITECTURE};
use windows::Win32::Graphics::Dxgi::*;

/// Cards with less of their own memory than this get it by themselves: every 8 GB card (they say a little under 8 GiB), no 10 GB one.
const SMALL: u64 = 9 << 30;
/// How often it is looked at, the least change asked again, the change said in the log, and the refusals after which it stops.
const EVERY: Duration = Duration::from_secs(1);
const STEP: u64 = 32 << 20;
const SAID: u64 = 256 << 20;
const TRIES: u32 = 5;

/// Whether it is on: `LARP_VRAM_RESERVE` if it says, else on a card of its own below [`SMALL`].
fn wanted(value: Option<&str>, memory: u64, shared: bool) -> bool {
    if shared {
        return false;
    }
    match value.map(|v| v.trim().to_ascii_lowercase()).as_deref() {
        Some("0" | "off" | "false" | "no") => false,
        Some("1" | "on" | "true" | "yes") => true,
        _ => memory != 0 && memory < SMALL,
    }
}

/// What to ask for, from what Windows says (`available` for a reservation, `current` reservation, `budget`), and what was asked before; `None`
/// to leave it as it is.
fn asked(available: u64, current: u64, budget: u64, before: Option<u64>) -> Option<u64> {
    let target = available.max(current).min(budget);
    let same = before.is_some_and(|b| b.abs_diff(target) < STEP && current.saturating_add(STEP) >= target);
    (target != 0 && !same).then_some(target)
}

struct State {
    adapter: Option<IDXGIAdapter3>,
    at: Option<Instant>,
    set: Option<u64>,
    refused: u32,
}

// SAFETY: the adapter is a free-threaded DXGI object, used under the lock only.
unsafe impl Send for State {}

static STATE: Mutex<Option<State>> = Mutex::new(None);

/// Whether it is on for this card, said once.
fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let Some(card) = super::card::get() else { return false };
        let mut arch = D3D12_FEATURE_DATA_ARCHITECTURE::default();
        // SAFETY: a plain question, with room for the answer.
        let asked = unsafe { card.device.CheckFeatureSupport(D3D12_FEATURE_ARCHITECTURE, (&raw mut arch).cast(), size_of_val(&arch) as u32) };
        let shared = asked.is_ok() && arch.UMA.as_bool();
        let value = std::env::var("LARP_VRAM_RESERVE").ok();
        let on = wanted(value.as_deref(), card.memory, shared);
        tracing::info!(
            "PC renderer: the card's memory reserved for the game (LARP_VRAM_RESERVE={}): {}; {} MiB of its own{}",
            value.as_deref().map_or("auto", str::trim),
            if on { "on" } else { "off" },
            card.memory >> 20,
            if shared { ", shares the PC's memory" } else { "" }
        );
        on
    })
}

/// A frame ended (`card::look`): the reservation looked at again, once a second at most.
pub(super) fn tick() {
    if !on() {
        return;
    }
    let Ok(mut state) = STATE.try_lock() else { return };
    let s = state.get_or_insert_with(|| {
        let adapter = super::card::get().and_then(|card| {
            // SAFETY: plain creations and questions.
            unsafe { CreateDXGIFactory2::<IDXGIFactory4>(DXGI_CREATE_FACTORY_FLAGS(0)).ok()?.EnumAdapterByLuid(card.device.GetAdapterLuid()).ok() }
        });
        State { adapter, at: None, set: None, refused: 0 }
    });
    if s.refused >= TRIES || s.at.is_some_and(|at| at.elapsed() < EVERY) {
        return;
    }
    s.at = Some(Instant::now());
    let Some(adapter) = s.adapter.clone() else { return };
    let mut said = DXGI_QUERY_VIDEO_MEMORY_INFO::default();
    // SAFETY: a plain question, with room for the answer.
    if unsafe { adapter.QueryVideoMemoryInfo(0, DXGI_MEMORY_SEGMENT_GROUP_LOCAL, &mut said) }.is_err() {
        return;
    }
    let budget = super::limit::of(said.Budget);
    let Some(target) = asked(said.AvailableForReservation, said.CurrentReservation, budget, s.set) else { return };
    // SAFETY: a plain request of the adapter's.
    match unsafe { adapter.SetVideoMemoryReservation(0, DXGI_MEMORY_SEGMENT_GROUP_LOCAL, target) } {
        Ok(()) => {
            if s.set.is_none_or(|b| b.abs_diff(target) >= SAID) {
                tracing::info!(
                    "PC renderer: {} MiB of the card's memory reserved for the game ({} MiB could be, the budget is {} MiB; LARP_VRAM_RESERVE)",
                    target >> 20,
                    said.AvailableForReservation >> 20,
                    budget >> 20
                );
            }
            (s.set, s.refused) = (Some(target), 0);
        }
        Err(e) => {
            s.refused += 1;
            if s.refused == TRIES {
                tracing::warn!("PC renderer: Windows refused the card's memory reservation {TRIES} times, not asked again: {e} (LARP_VRAM_RESERVE)");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn on_by_itself_for_8_gb_cards_and_smaller_only() {
        let gib = |n: u64| n << 30;
        assert!(wanted(None, gib(6), false));
        assert!(wanted(None, 8176u64 << 20, false));
        assert!(!wanted(None, gib(10), false));
        assert!(!wanted(None, gib(12), false));
        assert!(!wanted(None, 0, false));
        // The switch goes first; a card that shares the PC's memory never.
        assert!(!wanted(Some(" 0 "), gib(6), false));
        assert!(wanted(Some("1"), gib(16), false));
        assert!(!wanted(Some("1"), gib(6), true));
        assert!(wanted(Some("auto"), gib(8), false));
    }

    #[test]
    fn asks_for_what_can_be_reserved_within_the_budget_and_only_on_a_change() {
        let mib = |n: u64| n << 20;
        assert_eq!(asked(mib(4000), 0, mib(5000), None), Some(mib(4000)));
        assert_eq!(asked(mib(6000), 0, mib(5000), None), Some(mib(5000)));
        assert_eq!(asked(mib(100), mib(3000), mib(5000), None), Some(mib(3000)));
        assert_eq!(asked(0, 0, mib(5000), None), None);
        // Asked before and held: not again; moved by a step: again.
        assert_eq!(asked(mib(4010), mib(4000), mib(5000), Some(mib(4000))), None);
        assert_eq!(asked(mib(4100), mib(4000), mib(5000), Some(mib(4000))), Some(mib(4100)));
        // Asked before but not held (Windows gave less): again.
        assert_eq!(asked(mib(4000), mib(3000), mib(5000), Some(mib(4000))), Some(mib(4000)));
    }
}
