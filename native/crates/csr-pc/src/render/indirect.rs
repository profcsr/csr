//! Indirect draws and dispatches: what the card reads as their arguments, and what Direct3D runs of them.
//!
//! Every indirect call of the engine's is one record, read where the title wrote it ([`super::recorder`], `ExecuteIndirect` with a count of
//! one and no count buffer). Direct3D wants the record on four bytes and inside its buffer, with memory behind it; a record that is not is
//! refused here, not read past its buffer.
//!
//! Direct3D runs 65,535 groups in a dimension of a dispatch at most; what more does is undefined. The pack gives a program that reads the
//! number of its group in x alone a word it adds to that number ([`Source::FirstGroupX`]), so a dispatch of more groups runs in parts of
//! that many, each with the number of its first group there: every group runs once, as on the console. A direct dispatch is cut into parts
//! on the processor. The record of an indirect one is the card's to read: for the programs known to ask so many ([`OVER`]) a pass of ours
//! (`shaders/indirect.hlsl`, `split`) writes the parts' records into the card's own memory ([`Passes::scratch`]) just before they are
//! executed, and each is executed with its first group.
//!
//! For finding out why a card stops (`HUSTLER_INDIRECT_GUARD`, [`Guard`]), every indirect record can be copied the same way and executed from
//! there: as it is, or with what Direct3D cannot run emptied.
use std::sync::OnceLock;
use std::sync::Mutex;

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_SAMPLE_DESC;
use windows::core::w;

use super::plan::{Plan, Source};
use super::views::Blocks;
use crate::d3d::err;

/// The bytes of one record of each of the renderer's signatures (`Renderer::new`): draw, indexed draw, dispatch, mesh draw. A call runs one
/// record, so this is all the card reads of it.
pub(crate) const RECORD_BYTES: [u64; 4] = [16, 20, 12, 12];

/// The kinds of indirect calls by name, as [`RECORD_BYTES`] has them.
pub(crate) const KINDS: [&str; 4] = ["draw", "indexed", "dispatch", "mesh"];

/// `HUSTLER_PC_RENDER_SKIP_INDIRECT`, to find out whether a card stops at them (the picture loses what they draw): the kinds of indirect
/// calls left out, by name and separated by commas: `draw`, `indexed`, `dispatch`, `mesh`, or `all`. Unset: none. (`dispatch` leaves out
/// culling whose outputs later passes read: `mesh` and `draw` say more.)
pub(crate) fn skips(kind: usize) -> bool {
    static SKIPS: std::sync::OnceLock<[bool; 4]> = std::sync::OnceLock::new();
    SKIPS.get_or_init(|| skips_of(&std::env::var("HUSTLER_PC_RENDER_SKIP_INDIRECT").unwrap_or_default()))[kind]
}

fn skips_of(asked: &str) -> [bool; 4] {
    std::array::from_fn(|k| asked.split(',').map(str::trim).any(|w| w.eq_ignore_ascii_case("all") || w.eq_ignore_ascii_case(KINDS[k])))
}

/// Why a record cannot be read as it is, if it cannot: `at` its title address, `room` the bytes of its buffer from there on, `backed` whether
/// memory stands behind all of its bytes.
pub(crate) fn refused(kind: usize, address: u64, room: u64, backed: bool) -> Option<&'static str> {
    if address % 4 != 0 {
        Some("arguments of the card's off four bytes")
    } else if room < RECORD_BYTES[kind] {
        Some("arguments of the card's past their buffer's end")
    } else if !backed {
        Some("arguments of the card's without memory")
    } else {
        None
    }
}

/// The groups Direct3D runs in a dimension of one dispatch, at most.
pub(crate) const MOST: u32 = 65_535;

/// Whether a dispatch asks more groups in a dimension than Direct3D runs.
pub(crate) fn over(groups: [u32; 3]) -> bool {
    groups.iter().any(|&g| g > MOST)
}

/// `HUSTLER_INDIRECT_SPLIT`: whether dispatches of more groups than Direct3D runs are run in parts that it does. `0`/`off`: never; `1`/`on`:
/// those of a program with a group-base word, and of the indirect ones those of the programs known to ask so many; `all`: every indirect one
/// of a program with a group-base word too. Unset: `on` on every card (gate G4: every group runs once, as on the console; Direct3D leaves what
/// a driver does past 65,535 undefined).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Split {
    Off,
    On,
    All,
}

pub(crate) fn split_of(asked: Option<&str>) -> Split {
    match asked.map(str::trim) {
        Some("0" | "off") => Split::Off,
        Some("all") => Split::All,
        _ => Split::On,
    }
}

/// The parts of a direct dispatch of a program that adds the number of its first group in x (the pack's group-base word, [`Source::FirstGroupX`]):
/// the first group in x of each and its groups, at most [`MOST`] in every dimension. Every group runs once, in x as its number. Such a program
/// reads its group's number in x alone, so the parts in y and z run the same groups again, as the console's dispatch does.
pub(crate) fn direct_parts(groups: [u32; 3]) -> Vec<(u32, [u32; 3])> {
    let pieces = |n: u32| (0..n.div_ceil(MOST)).map(move |i| (i * MOST, (n - i * MOST).min(MOST)));
    let mut parts = Vec::new();
    for (_, z) in pieces(groups[2]) {
        for (_, y) in pieces(groups[1]) {
            for (first, x) in pieces(groups[0]) {
                parts.push((first, [x, y, z]));
            }
        }
    }
    parts
}

/// Whether a pipeline's program takes the number of its first group in x ([`direct_parts`]).
pub(crate) fn has_group_base(plan: &Plan) -> bool {
    plan.stages.iter().filter_map(|s| s.words.as_ref()).any(|w| w.from.iter().any(|(_, s)| *s == Source::FirstGroupX))
}

/// The programs whose indirect dispatches ask more than 65,535 groups in x, by hash, in order (ours: larp-gpu `indirect.rs` OVER, from
/// readbacks of the title's records; most only at large sizes: the trail map and the sprite atlas at any). The three TemporalResolve1
/// programs and the water's second resolve ask so many with the reflections traced at full size (the pack's rules `LARP_REFLECTION_FULL_RES`
/// and `LARP_WATER_FULL_RES`): from tequila (recompdev/tequila main d2f9bf172d, `crates/larp-gpu/src/indirect.rs`, after NEAT v0.2.0
/// 0b50429 + f4a371c, GPL-3.0-or-later).
pub(crate) const OVER: [u64; 24] = [
    0x0b66_319d_2ec8_ee68, // Primary_GenerateShaderBins: 72,480 at 2160p
    0x0ea6_fac3_8d09_6770, // DenoiseShadowMaskLDSPacked: by content
    0x0f30_3afc_7d91_c03a, // TrailMapBlitBlurCombineFade_indirect: 65,536 at any size
    0x0ffd_3b91_1e35_e7d0, // TemporalResolve1_Opaque_FrameStatistics: 129,600 at 2160p, reflections at full size
    0x1a90_e862_51be_0059, // IndirectApplyDiffusionInScattering: about 130,000 at native 2160p
    0x1f1f_bd86_759b_3da2, // ProjDecalReduceClassification_Scalarized: 129,600 at 2160p
    0x2561_af95_77c4_7289, // ptfx lightAtlas_Sprite: 65,536 at any size (no group base in this pack: told)
    0x27ed_a70a_9b51_b1b7, // Primary_SpatialFilter: 72,480 at 2160p
    0x2dc3_64df_5d32_78b8, // FinalGather_0_1_1_0: 115,200 at 1440p
    0x2fe0_7814_6e70_45ff, // Primary_Shade: 72,480 at 2160p
    0x3499_2f2b_65a7_89a5, // TemporalResolve1_Alpha: 129,600 at 2160p
    0x4a1a_6cda_9de2_974b, // Primary_ShadeCopy: up to 88,704 at 2160p
    0x559d_9f01_84e1_5fe3, // TraceShadowRays_Checkerboard: by content
    0x6547_aeee_f562_cc81, // TemporalResolve1_Opaque: 129,600 at 2160p, reflections at full size
    0x7188_3e40_620a_567a, // TemporalResolve2_Opaque_FrameStatistics: 129,600 at 2160p
    0x731a_3917_1b56_8298, // IndirectApplyDiffusionInScattering_HeatHaze: as 1a90e862
    0x940c_2635_dc13_12f4, // FinalGather_1_1_1_0: 115,200 at 1440p
    0x9a33_a94e_2820_9a2f, // TemporalResolve2_Water: 129,600 at 2160p, reflections at full size
    0xb968_8048_2a17_f632, // ProjDecalReduceClassification_Vectorized
    0xc418_3d3c_bee2_8e8e, // ProjDecalResolve_Vectorized
    0xcad2_edef_5ece_a3ba, // Transmission: 129,600 at 2160p
    0xcdaa_46da_629c_a631, // TemporalResolve1_Water: 129,600 at 2160p, reflections at full size
    0xcfd8_3392_ec9a_e408, // Primary_GatherCopy: up to 88,416 at 2160p
    0xe4a9_f58e_3acf_cf7b, // ProjDecalResolve_Scalarized
];

/// The most parts of a split indirect dispatch: the split pass writes that many records (`shaders/indirect.hlsl`, `numthreads(16, 1, 1)`).
pub(crate) const MOST_PARTS: u32 = 16;

/// `HUSTLER_INDIRECT_PARTS`: the parts of an indirect dispatch that is split, 2 to [`MOST_PARTS`] (unset: 16, 1,048,560 groups in x: eight
/// times the most of any record seen at 2160p, 130,680, and as many as the pass writes). A record of more runs its first so many groups and is
/// told (gate G4 counts it).
pub(crate) fn parts_of(asked: Option<&str>) -> u32 {
    asked.and_then(|a| a.trim().parse::<u32>().ok()).unwrap_or(MOST_PARTS).clamp(2, MOST_PARTS)
}

/// `HUSTLER_INDIRECT_GUARD` (for finding out; slow, a pass a call): `count` copies every indirect record as it is into the card's own memory
/// and executes it from there (if a card then stays up, it is where the records lie, not what they say), and counts those Direct3D cannot run;
/// `on` empties those too, which changes the picture; `after` does that only in the frame in which a dispatch was left out and the next
/// (its pipeline failed or was not ready in time: if it writes the arguments of a later call, that call reads what was there before). Unset:
/// off.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Guard {
    Off,
    Count,
    On,
    After,
}

impl Guard {
    /// See [`Indirect::guards`].
    fn mode(self, left_out: bool) -> Option<u32> {
        match self {
            Guard::Off => None,
            Guard::Count => Some(0),
            Guard::On => Some(1),
            Guard::After => left_out.then_some(1),
        }
    }
}

pub(crate) fn guard_of(asked: Option<&str>) -> Guard {
    match asked.map(str::trim) {
        Some("count") => Guard::Count,
        Some("on" | "1") => Guard::On,
        Some("after") => Guard::After,
        _ => Guard::Off,
    }
}

/// The scratch ring's pieces a recorder takes, and the bytes of one split's records and of one guarded record in it.
pub(crate) const SCRATCH_PIECE: u64 = 16 << 10;
pub(crate) const SPLIT_BYTES: u64 = 16 * 12;
pub(crate) const GUARD_BYTES: u64 = 32;
/// The ring: room for a few frames of splits, and with the guard for every record of a few frames (the first frame of a world has some
/// 600,000).
const SCRATCH_BYTES: u64 = 4 << 20;
const GUARDED_BYTES: u64 = 128 << 20;
const SPLIT: &[u8] = include_bytes!("../../shaders/indirect_split.dxil");
const GUARD: &[u8] = include_bytes!("../../shaders/indirect_guard.dxil");
/// The counters' words (`shaders/indirect.hlsl`).
const TOLD: usize = 8;

/// What of the card's the passes need.
pub(crate) struct Passes {
    pub(crate) signature: ID3D12RootSignature,
    pub(crate) split: ID3D12PipelineState,
    pub(crate) guard: ID3D12PipelineState,
    /// The card's own memory the records are written to, in pieces a frame ([`SCRATCH_PIECE`]).
    pub(crate) scratch: ID3D12Resource,
    pub(crate) scratch_va: u64,
    pub(crate) pieces: Blocks,
    /// The counters, in memory the processor reads (0: in the card's own, where it cannot: they are not told).
    told: ID3D12Resource,
    pub(crate) told_va: u64,
    told_cpu: usize,
}

/// What the renderer keeps of all this.
pub(crate) struct Indirect {
    pub(crate) split: Split,
    pub(crate) guard: Guard,
    pub(crate) parts: u32,
    device: ID3D12Device,
    passes: OnceLock<Option<Passes>>,
    told: Mutex<[u32; TOLD]>,
}

// SAFETY: D3D12 objects are free-threaded; the counters' memory is only read.
unsafe impl Send for Indirect {}
// SAFETY: as above.
unsafe impl Sync for Indirect {}

impl Indirect {
    pub(crate) fn new(device: &ID3D12Device, split: Split) -> Indirect {
        let parts = parts_of(std::env::var("HUSTLER_INDIRECT_PARTS").ok().as_deref());
        let guard = guard_of(std::env::var("HUSTLER_INDIRECT_GUARD").ok().as_deref());
        if guard != Guard::Off {
            tracing::warn!(?guard, "PC renderer: every indirect record goes through a pass of ours (HUSTLER_INDIRECT_GUARD, for finding out; slow)");
        }
        Indirect { split, guard, parts, device: device.clone(), passes: OnceLock::new(), told: Mutex::new([0; TOLD]) }
    }

    /// The guard's mode for a record (`shaders/indirect.hlsl`: 0 copy and count, 1 empty what cannot run), if it is guarded; `left_out`: a
    /// dispatch was left out in this frame or the last.
    pub(crate) fn guards(&self, left_out: bool) -> Option<u32> {
        self.guard.mode(left_out)
    }

    /// Whether the indirect dispatches of a program are split.
    pub(crate) fn splits(&self, hash: Option<u64>) -> bool {
        match self.split {
            Split::Off => false,
            Split::On => hash.is_some_and(|h| OVER.binary_search(&h).is_ok()),
            Split::All => true,
        }
    }

    /// The passes if they were made.
    pub(crate) fn passes_made(&self) -> Option<&Passes> {
        self.passes.get().and_then(Option::as_ref)
    }

    /// The passes, made the first time they are wanted. `None`: they cannot be made (said once); calls are recorded as they were.
    pub(crate) fn passes(&self) -> Option<&Passes> {
        self.passes
            .get_or_init(|| {
                Passes::new(&self.device, if self.guard == Guard::Off { SCRATCH_BYTES } else { GUARDED_BYTES })
                    .inspect(|_| tracing::info!("PC renderer: indirect dispatches of more than 65,535 groups run in parts of {} at most", self.parts))
                    .inspect_err(|e| tracing::warn!("PC renderer: no pass for indirect arguments, they are run as written: {e}"))
                    .ok()
            })
            .as_ref()
    }

    /// The engine's frame ended and counts: pieces of the ring from frames long done are free again, and what the counters say anew is told.
    pub(crate) fn frame(&self) {
        let Some(p) = self.passes.get().and_then(Option::as_ref) else { return };
        p.pieces.frame();
        if p.told_cpu == 0 {
            return;
        }
        // SAFETY: the counters' mapped words, which only the card writes.
        let now: [u32; TOLD] = std::array::from_fn(|i| unsafe { std::ptr::read_volatile((p.told_cpu as *const u32).add(i)) });
        let mut was = self.told.lock().unwrap_or_else(|e| e.into_inner());
        if now == *was {
            return;
        }
        if now[0] != was[0] {
            tracing::warn!(
                "PC renderer: {} indirect dispatches asked more groups in x than {} parts run (at most {}; one by a program ending in {:08x}): their first {} ran; raise HUSTLER_INDIRECT_PARTS",
                now[0],
                self.parts,
                now[1],
                now[2],
                self.parts * MOST
            );
        }
        if now[3] != was[3] {
            tracing::warn!("PC renderer: {} indirect dispatches to be split had a record nothing filled (y or z past 65,535, or x of all ones): they ran nothing", now[3]);
        }
        if now[4..] != was[4..] {
            let kept = if self.guard == Guard::Count { "run as written" } else { "emptied" };
            tracing::warn!(
                "PC renderer: of {} indirect records guarded, {} mesh draws past Direct3D's limits, {} dispatches past 65,535 groups, {} draws of all ones ({kept}; the last by a program ending in {:08x})",
                now[7],
                now[4],
                now[5],
                now[6],
                now[2]
            );
        }
        *was = now;
    }
}

impl Passes {
    fn new(device: &ID3D12Device, bytes: u64) -> Result<Passes, String> {
        let code = |bytes: &[u8]| D3D12_SHADER_BYTECODE { pShaderBytecode: bytes.as_ptr().cast(), BytecodeLength: bytes.len() };
        // SAFETY: plain creations; a program of ours whose root signature stands in it.
        unsafe {
            let signature: ID3D12RootSignature = device.CreateRootSignature(0, SPLIT).map_err(err("the indirect pass's root signature"))?;
            let make = |bytes: &[u8]| {
                let mut desc = D3D12_COMPUTE_PIPELINE_STATE_DESC { pRootSignature: std::mem::ManuallyDrop::new(Some(signature.clone())), CS: code(bytes), ..Default::default() };
                let made = device.CreateComputePipelineState::<ID3D12PipelineState>(&desc);
                std::mem::ManuallyDrop::drop(&mut desc.pRootSignature);
                made.map_err(err("an indirect pass"))
            };
            let (split, guard) = (make(SPLIT)?, make(GUARD)?);
            // (As the builds' own buffers: of the card's memory, for shaders to write, without a layout.)
            let scratch = super::rays::own_buffer(device, bytes)?;
            let _ = scratch.SetName(w!("indirect arguments of ours"));
            // (Without memory of the card's the processor reads, the counters are kept where it cannot.)
            let mut cpu = std::ptr::null_mut();
            // (Of ordinary memory where the card's memory for the processor is, `cvv::SHARED`.)
            let readable = if super::cvv::shared(device) { super::cvv::SHARED } else { D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_GPU_UPLOAD, ..Default::default() } };
            let told = match buffer(device, readable, 256) {
                Ok(told) if told.Map(0, None, Some(&mut cpu)).is_ok() => {
                    std::ptr::write_bytes(cpu.cast::<u8>(), 0, 256);
                    told
                }
                _ => {
                    cpu = std::ptr::null_mut();
                    super::rays::own_buffer(device, 256)?
                }
            };
            Ok(Passes {
                signature,
                split,
                guard,
                scratch_va: scratch.GetGPUVirtualAddress(),
                scratch,
                pieces: Blocks::new(bytes / SCRATCH_PIECE),
                told_va: told.GetGPUVirtualAddress(),
                told_cpu: cpu as usize,
                told,
            })
        }
    }

    /// What the passes wrote is there for the calls that read it as arguments.
    pub(crate) fn barrier(list: &ID3D12GraphicsCommandList7) {
        let b = D3D12_GLOBAL_BARRIER {
            SyncBefore: D3D12_BARRIER_SYNC_COMPUTE_SHADING,
            SyncAfter: D3D12_BARRIER_SYNC_EXECUTE_INDIRECT,
            AccessBefore: D3D12_BARRIER_ACCESS_UNORDERED_ACCESS,
            AccessAfter: D3D12_BARRIER_ACCESS_INDIRECT_ARGUMENT,
        };
        let group = D3D12_BARRIER_GROUP { Type: D3D12_BARRIER_TYPE_GLOBAL, NumBarriers: 1, Anonymous: D3D12_BARRIER_GROUP_0 { pGlobalBarriers: &b } };
        // SAFETY: a list of the caller's; the barrier lives for the call.
        unsafe { list.Barrier(&[group]) };
    }
}

impl Drop for Passes {
    fn drop(&mut self) {
        if self.told_cpu != 0 {
            // SAFETY: mapped in `new`.
            unsafe { self.told.Unmap(0, None) };
        }
    }
}

/// A buffer shaders write that the processor reads in place.
fn buffer(device: &ID3D12Device, properties: D3D12_HEAP_PROPERTIES, bytes: u64) -> Result<ID3D12Resource, String> {
    let desc = D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
        Width: bytes,
        Height: 1,
        DepthOrArraySize: 1,
        MipLevels: 1,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
        Flags: D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
        ..Default::default()
    };
    let mut made: Option<ID3D12Resource> = None;
    // SAFETY: a plain creation.
    unsafe { device.CreateCommittedResource(&properties, D3D12_HEAP_FLAG_NONE, &desc, D3D12_RESOURCE_STATE_COMMON, None, &mut made) }
        .map_err(err("a buffer for indirect arguments"))?;
    made.ok_or_else(|| "no buffer for indirect arguments".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_off_four_bytes_past_their_buffer_or_without_memory_are_refused() {
        assert_eq!(refused(0, 0x1000, 16, true), None);
        assert_eq!(refused(1, 0x1000, 20, true), None);
        assert!(refused(1, 0x1000, 19, true).is_some(), "an indexed record is 20 bytes");
        assert!(refused(2, 0x1002, 64, true).is_some());
        assert!(refused(3, 0x1000, 64, false).is_some());
        assert_eq!(refused(3, 0x1000, 12, true), None);
    }

    /// Every group of the dispatch runs as often as in it (once in x, by its number), and no part asks more than Direct3D runs.
    fn exactly_covered(groups: [u32; 3]) {
        let parts = direct_parts(groups);
        let mut times = vec![0u64; groups[0] as usize];
        for &(first, [x, y, z]) in &parts {
            assert!(x <= MOST && y <= MOST && z <= MOST && x > 0, "{groups:?}: {first} {x} {y} {z}");
            assert_eq!(first % MOST, 0, "the first group of a part is a multiple of 65,535");
            times[first as usize..(first + x) as usize].iter_mut().for_each(|t| *t += u64::from(y) * u64::from(z));
        }
        let each = u64::from(groups[1]) * u64::from(groups[2]);
        assert!(times.iter().all(|&t| t == each), "{groups:?}");
        let all: u64 = parts.iter().map(|(_, [x, y, z])| u64::from(*x) * u64::from(*y) * u64::from(*z)).sum();
        assert_eq!(all, u64::from(groups[0]) * each);
    }

    #[test]
    fn dispatches_past_the_limit_run_every_group_once_in_parts() {
        for groups in [[65_536, 1, 1], [129_600, 1, 1], [130_680, 1, 1], [259_200, 1, 1], [65_535 * 4, 1, 1], [65_535 * 4 + 1, 2, 1], [70_000, 70_000, 1], [3, 1, 140_000], [65_535, 1, 1]] {
            exactly_covered(groups);
        }
        assert_eq!(direct_parts([259_200, 1, 1]).iter().map(|p| p.0).collect::<Vec<_>>(), [0, 65_535, 131_070, 196_605]);
        assert_eq!(direct_parts([65_536, 2, 1]), [(0, [65_535, 2, 1]), (65_535, [1, 2, 1])]);
        assert!(direct_parts([0, 1, 1]).is_empty() && direct_parts([70_000, 0, 1]).is_empty(), "no groups: nothing runs");
        assert!(over([65_536, 1, 1]) && over([1, 1, 65_536]) && !over([65_535, 65_535, 65_535]));
    }

    #[test]
    fn splits_are_on_for_every_card_unless_asked_otherwise() {
        assert_eq!(split_of(None), Split::On, "every card, by default");
        assert_eq!((split_of(Some("0")), split_of(Some("off")), split_of(Some("1")), split_of(Some("all"))), (Split::Off, Split::Off, Split::On, Split::All));
        assert_eq!((parts_of(None), parts_of(Some("4")), parts_of(Some("1")), parts_of(Some("99"))), (16, 4, 2, 16));
        assert!(u64::from(parts_of(None)) * u64::from(MOST) >= 8 * 130_680);
    }

    #[test]
    fn the_programs_split_are_sorted_and_only_those_unless_all_are_asked() {
        assert!(OVER.windows(2).all(|w| w[0] < w[1]), "OVER must be sorted for its binary search");
        assert_eq!((parts_of(None), parts_of(Some("1")), parts_of(Some("8")), parts_of(Some("99")), parts_of(Some("x"))), (16, 2, 8, 16, 16));
        assert!(SPLIT_BYTES >= 12 * u64::from(MOST_PARTS) && SPLIT_BYTES % 16 == 0 && SCRATCH_PIECE >= SPLIT_BYTES, "16 parts at most, on 16 bytes, in a piece");
    }

    #[test]
    fn the_guard_is_off_unless_asked() {
        assert_eq!((guard_of(None), guard_of(Some("count")), guard_of(Some("on")), guard_of(Some("yes"))), (Guard::Off, Guard::Count, Guard::On, Guard::Off));
        let after = guard_of(Some("after"));
        assert_eq!((after.mode(false), after.mode(true)), (None, Some(1)), "after a dispatch was left out alone");
        assert_eq!((Guard::Count.mode(false), Guard::On.mode(false), Guard::Off.mode(true)), (Some(0), Some(1), None));
        assert!(GUARD_BYTES >= RECORD_BYTES[1] && GUARD_BYTES % 16 == 0);
    }

    /// The programs we embed are signed and are their source's compile.
    #[test]
    fn the_passes_are_their_sources_signed_compile() {
        for (entry, code, file) in [("split", SPLIT, "indirect_split"), ("guard", GUARD, "indirect_guard")] {
            compiled_again(entry, code, file);
        }
    }

    fn compiled_again(entry: &str, code: &[u8], file: &str) {
        assert!(code.starts_with(b"DXBC") && code[4..20].iter().any(|&b| b != 0), "compiled with dxil.dll beside dxc.exe");
        use crate::render::pipelines::tests::{DXC, dxc_is_ours};
        if !std::path::Path::new(DXC).exists() {
            eprintln!("skipped: no dxc at {DXC}");
            return;
        }
        if !dxc_is_ours() {
            return;
        }
        let hlsl = concat!(env!("CARGO_MANIFEST_DIR"), "/shaders/indirect.hlsl");
        let out = std::env::temp_dir().join(format!("csr-{file}-{}.dxil", std::process::id()));
        let run = std::process::Command::new(DXC).args(["-T", "cs_6_6", "-E", entry, "-Fo"]).arg(&out).arg(hlsl).output().unwrap();
        assert!(run.status.success(), "dxc: {}", String::from_utf8_lossy(&run.stderr));
        let again = std::fs::read(&out).unwrap();
        let _ = std::fs::remove_file(&out);
        assert!(again == code, "shaders/{file}.dxil is not this source's compile: make it again as its header says");
    }

    #[test]
    fn the_kinds_left_out_are_read_by_name() {
        assert_eq!(skips_of(""), [false; 4]);
        assert_eq!(skips_of("mesh"), [false, false, false, true]);
        assert_eq!(skips_of(" draw , Indexed"), [true, true, false, false]);
        assert_eq!(skips_of("all"), [true; 4]);
    }
}
