//! csr's system-layer extras (CARRY-MERGED.md).
//!
//! * [`toast`]: the achievement toast's queue (`LARP_ACH_TOAST`, off), drawn by csr's overlay.
//! * [`reads`]: the in-RAM cache of unpacked reads and the read-ahead (`LARP_INFLATE_CACHE*`, `LARP_STREAM_READ_AHEAD`, off).
//! * `tests/switch_registry.rs`: every switch named in code is a row of `docs/SWITCHES.md`.
pub mod reads;
pub mod toast;
