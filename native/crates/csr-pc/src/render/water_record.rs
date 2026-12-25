//! The record the water reflections' second temporal resolve is dispatched from, with the reflections traced at the screen's resolution
//! (`global_illumination_quality` ultra, which no console runs).
//!
//! The title dispatches CS_TemporalResolve2_Water (`9a33a94e28209a2f`) indirectly from the record of the half-size reflection, and keeps a
//! record for the full size 64 bytes before it in the same buffer. With the reflection at full size it fills that one alone: the dispatch
//! then runs the groups of a record that is not the frame's (none, or those of the size before). The pack's rules for the program
//! (`tools/pack`, `csr-translator` `by_hash/water_resolve.rs`, `LARP_WATER_FULL_RES`) make it run four groups a tile at full size; this
//! runs it from the full-size record, which counts them so.
//!
//! Full size is when the reflection the program reads (`t`, table 1 entry 13) and the picture it writes (`u`, table 1 entry 16) are as
//! large as each other; at the console's half size nothing changes. From larp-more-better v0.8.1 by REA (`crates/larp-gpu/src/draw/water.rs`,
//! GPL-3.0-or-later), after Nerr's water resolve (larp-nerr f73e22b, VODKA #533), written again for this renderer.
//!
//! `LARP_WATER_FULL_RECORD`: on unless `0`, `off` or `false`.
use std::sync::OnceLock;

use super::*;

/// The program, by its sum ([`crate::render::created::hash`]).
pub(super) const RESOLVE: u64 = 0x9a33_a94e_2820_9a2f;

/// How far before the half-size record the full-size one lies.
pub(super) const RECORD_DISTANCE: u64 = 64;

/// The views the program reads and writes, as (root slot, table entry): the reflection and the picture.
const TRACED: (u8, u32) = (1, 13);
const WRITTEN: (u8, u32) = (1, 16);

/// `D3D12_SRV_DIMENSION_TEXTURE2D` and `D3D12_UAV_DIMENSION_TEXTURE2D`.
const TEXTURE2D: u32 = 4;

pub(super) fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| on_of(std::env::var("LARP_WATER_FULL_RECORD").ok().as_deref()))
}

fn on_of(asked: Option<&str>) -> bool {
    !asked.is_some_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "0" | "off" | "false"))
}

/// The record to run: the full-size one when the reflection is at full size and that record lies in the same buffer (`at`: the half-size
/// record's place in its buffer), else the one the title named.
pub(super) fn record(address: u64, at: u64, traced: Option<[u64; 2]>, written: Option<[u64; 2]>) -> u64 {
    match (traced, written) {
        (Some(t), Some(w)) if t == w && t[0] > 0 && t[1] > 0 && at >= RECORD_DISTANCE && address % 4 == 0 => address - RECORD_DISTANCE,
        _ => address,
    }
}

/// The size of a level of a texture of `width` x `height`.
fn level(width: u64, height: u32, mip: u32) -> Option<[u64; 2]> {
    (mip < 16).then(|| [(width >> mip).max(1), u64::from((height >> mip).max(1))])
}

impl Recorder {
    /// The record a dispatch of [`RESOLVE`] at `address` is to run from ([`record`]); any other program's, as it is.
    ///
    /// # Safety
    /// As [`Self::dispatch`], before its arguments are set.
    pub(super) unsafe fn water_record(&mut self, pipe: Pipe, made: &Made, address: u64) -> u64 {
        if self.hashes()[0] != Some(RESOLVE) || !on() {
            return address;
        }
        let r = self.shared();
        // (the program reads and writes the two views, as the pack's binding data says)
        let named = |at: (u8, u32), shader: bool| {
            made.plan.stages.iter().any(|s| if shader { &s.srvs } else { &s.uavs }.iter().flat_map(|run| &run.views).any(|(_, v)| (v.slot, v.entry) == at))
        };
        if !named(TRACED, true) || !named(WRITTEN, false) {
            return address;
        }
        let title = r.space.title_address(address);
        let Some((_, at)) = r.space.place(title) else { return address };
        // SAFETY: the caller's; the tables as the dispatch's arguments will have them.
        let (traced, written) = unsafe {
            let n = usize::from(pipe != Pipe::Graphics);
            if let Some(roots) = pipe.roots(self.ctx) {
                for i in 0..4 {
                    self.table(pipe, n, i, &roots);
                }
            }
            (self.size_at(pipe, TRACED, true), self.size_at(pipe, WRITTEN, false))
        };
        let chosen = record(address, at, traced, written);
        if chosen != address {
            self.tally.water_records += 1;
        }
        chosen
    }

    /// The size of the level of the texture a view of the dispatch's tables shows, if it is a 2D texture's.
    unsafe fn size_at(&mut self, pipe: Pipe, (slot, entry): (u8, u32), shader: bool) -> Option<[u64; 2]> {
        // SAFETY: the caller's.
        let says = unsafe { self.says(pipe, slot, entry) }?;
        let (object, desc) = match says {
            Says::Shader { resource, desc } if shader => (resource.object, desc),
            Says::Unordered { resource, desc } if !shader => (resource.object, desc),
            Says::Placed { unordered, resource, desc } if unordered != shader && resource[0] != D3D12_RESOURCE_DIMENSION_BUFFER.0 as u32 => {
                let address = self.r.space.title_address(u64::from(desc[10]) | u64::from(desc[11]) << 32);
                (self.r.textures.target_at(address).or_else(|| self.r.textures.copied_at(address))?, desc[..10].try_into().ok())
            }
            _ => return None,
        };
        let tex = self.r.textures.get(object)?;
        let mip = match desc {
            None => 0,
            Some(d) if d[1] == TEXTURE2D => d[if shader { 4 } else { 2 }],
            Some(_) => return None,
        };
        level(tex.title.width, tex.title.height, mip)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_full_record_only_at_full_size_and_inside_the_buffer() {
        let full = Some([1920, 1080]);
        assert_eq!(record(4096 + 64, 64, full, full), 4096);
        assert_eq!(record(4096 + 84, 84, full, full), 4116);
        // the half-size record at the buffer's start: none before it
        for at in [0, 60] {
            assert_eq!(record(4096 + at, at, full, full), 4096 + at);
        }
        // the console's half size, or sizes that do not say
        for traced in [Some([960, 540]), Some([960, 1080]), Some([1920, 540]), None, Some([0, 0])] {
            assert_eq!(record(4160, 64, traced, full), 4160);
        }
        assert_eq!(record(4160, 64, Some([0, 0]), Some([0, 0])), 4160);
        assert_eq!(record(4162, 66, full, full), 4162);
    }

    #[test]
    fn a_level_halves_to_one() {
        assert_eq!(level(1920, 1080, 0), Some([1920, 1080]));
        assert_eq!(level(1920, 1080, 1), Some([960, 540]));
        assert_eq!(level(2, 2, 5), Some([1, 1]));
        assert_eq!(level(2, 2, 40), None);
    }

    #[test]
    fn on_unless_asked_off() {
        assert!(on_of(None));
        assert!(on_of(Some("1")));
        for off in ["0", "off", "OFF", " false "] {
            assert!(!on_of(Some(off)));
        }
    }
}
