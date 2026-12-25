//! Rules for single programs, keyed by hash: what the general forms cannot give a program, and
//! what in its console code justifies the exception. The title is never updated, so a program's
//! code never changes and a rule here is for good. A rule belongs here when only that program
//! needs it; what many programs need is a rule of the translation itself.
//!
//! Three kinds of rule, each with the key available where it is consulted:
//!
//! - Replaced code ([`CODE`]): a stretch of the program's GFX10 code is swapped for other
//!   GFX10 code before the program is decoded (a program may have several such stretches),
//!   on a host of 32-lane waves or on every host as the rule says ([`replace_code`],
//!   consulted from [`crate::native::NativeProgram::patched_code`], which every translation
//!   path builds its IR from). What follows – IR, structurisation, lowering – then treats the
//!   program like any other. The key is the length and FNV-1a of the code, the only bytes
//!   that path holds.
//! - Lowering rules ([`Rules`], [`TABLE`]): what the lowering does differently for the
//!   program ([`rules`], entered in `emit` for every form tried). The key is the first 8
//!   bytes of the BLAKE3 hash of the container's `DXIL` part (the console code and its stage
//!   data): the 16 hex digits whose first 8 the `translate` tool prints as `~code` beside a
//!   container's `#hash`.
//!
//! - Rules by the program's own hash ([`Rule`], [`WHOLE`], [`IDLE_LDS_READS`], and the
//!   lowering lists [`ALIKE`], [`HALF_WAVE_LDS`], [`BATCHED_LANE_READS`], [`COUNTED_VIEWS`],
//!   [`CHOSEN_SAMPLERS`], [`OWN_BARRIERS`], [`ORDERED_VIEWS`], [`EXCHANGED_ADDS`],
//!   [`BOUNDED_SCALAR_READS`], [`STRIPPED_GONE`]): a
//!   form chosen for the program in `emit`, or a lowering detail ([`rule`], [`idle_lds_reads`],
//!   [`lowering`], [`stripped_gone`]: the lists' analyses are general, the lists say for which
//!   programs they are on). The key is the hash a program is known by ([`hash`]): the first 16 hex digits of the BLAKE3 of
//!   its container, which the saved shaders, the logs and the crash reports name it with.
//!
//! Containers that differ only around the code share either of the first two keys, so such a
//! rule holds for each of them; a rule of the third kind is for the one container.

use crate::dxbc::{Container, FourCC};
use crate::ir::Reg;

/// A stretch of one program's code replaced by other code.
pub(crate) struct Code {
    /// The key: the length in bytes and the FNV-1a (64-bit) of the program's GFX10 code as
    /// stored, which is what is replaced. (Containers that differ only around the code share a
    /// rule.)
    pub len: usize,
    pub fnv: u64,
    /// The bytes replaced, `from..to`: `words`, then `s_nop` up to `to`.
    pub from: usize,
    pub to: usize,
    pub words: &'static [u32],
    /// Whether the rule holds on every host, or only on one of 32-lane waves (code that has
    /// no form there; a host with the console's waves runs the title's code as it is).
    pub every_host: bool,
}

/// The table.
pub(crate) const CODE: &[Code] = include!("by_hash/code.rs");

/// The replacement of CS_DefragHeap_ComputeRelocations' scan (0xcc..0x5dc), for the two builds
/// of the program in [`CODE`]: see the comment of the first.
const DEFRAG_SCAN: &[u32] = include!("by_hash/defrag_scan.rs");

/// `LARP_SUN_TILE_PACK` (on unless `=0`, `off` or `false`): the sun-shadow tile byte of
/// deferred_tiled CS_DepthProcessingHBO (2f03a2df10503cef) packed as the console stores it.
/// From nerofrizzy/Whiskey v0.1.1 (GPL-3.0), checked against this title's code:
///
/// The program packs a byte for each 16x16 tile: the low field `s8` is `s21 & 15` or 2
/// (0x1318..0x1348), the high field `s20` a wave's OR of each lane's material flags, which
/// hold the marker 45 (bit 5; the program tests `s21 & 32` at 0xc5c), so `s20 << 4` passes 8
/// bits. The console's `image_store` at 0x13e4 keeps the low 8 bits; a host's typed store
/// saturates the value to 255, every flag of the tile set, bit 1 (skip the shadow
/// classification) with them: flickering black squares on sunlit railings, docks and trees.
/// The two words make `((s20 & 15) << 4) + s8`, the low byte of `s8 | s20 << 4` (the fields
/// are disjoint). `s9` is loaded again at 0x1358 and no SCC is read before 0x1390.
///
/// Its sibling without HBO, CS_DepthProcessing (6298cb5bfeb38e94, code 5376 B, FNV-1a
/// 0xef595edc73bcedba), packs the same byte (NEAT v0.2.0 326e4a7, via tequila 09021eb0f7,
/// GPL-3.0-or-later; checked against this title's code): `s16` is the wave's OR of the
/// material flags (0x840), `s10` is `s17 & 15` or 2 (0xc68-0xc8c), `s_lshl_b32 s11, s16, 4`
/// at 0xc6c and `s_or_b32 s44, s10, s11` at 0xca4, `s44` stored by the typed `image_store`
/// at 0xd34 (through v23, 0xcc0). `s16` is read at 0xc6c before `s_load_dwordx8 s[16:23]`
/// (0xc80) writes it, `s11` (and `s10`) are loaded again at 0xca8, and the SCC the two
/// words set is written again at 0xcd4 with nothing reading it between.
const SUN_TILE_PACK: &[Code] = &[
    Code {
        len: 7424,
        fnv: 0x7c6d_ae8c_1b0c_607b,
        every_host: true,
        from: 0x1330,
        to: 0x1334,
        words: &[0x8709_8F14], // s_and_b32 s9, s20, 15 (was s_lshl_b32 s9, s20, 4)
    },
    Code {
        len: 7424,
        fnv: 0x7c6d_ae8c_1b0c_607b,
        every_host: true,
        from: 0x1354,
        to: 0x1358,
        words: &[0x98AE_0809], // s_lshl4_add_u32 s46, s9, s8 (was s_or_b32 s46, s8, s9)
    },
    // CS_DepthProcessing (6298cb5bfeb38e94).
    Code {
        len: 5376,
        fnv: 0xef59_5edc_73bc_edba,
        every_host: true,
        from: 0x0c6c,
        to: 0x0c70,
        words: &[0x870B_8F10], // s_and_b32 s11, s16, 15 (was s_lshl_b32 s11, s16, 4)
    },
    Code {
        len: 5376,
        fnv: 0xef59_5edc_73bc_edba,
        every_host: true,
        from: 0x0ca4,
        to: 0x0ca8,
        words: &[0x98AC_0A0B], // s_lshl4_add_u32 s44, s11, s10 (was s_or_b32 s44, s10, s11)
    },
];

fn sun_tile_pack() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| {
        !std::env::var("LARP_SUN_TILE_PACK")
            .is_ok_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "0" | "off" | "false"))
    })
}

/// A one-word [`Code`] rule of [`HAZE_TIGHT_HISTORY`] at `at` of the program's code.
const fn haze(len: usize, fnv: u64, at: usize, words: &'static [u32; 1]) -> Code {
    Code { len, fnv, from: at, to: at + 4, words, every_host: true }
}

/// `LARP_HAZE_TIGHT_HISTORY` (off unless `1`, `on`, `true` or `yes`; a launcher picture option,
/// not the console's picture): the haze reconstruction's history held tighter. From vodka PR
/// #4018 (8bc50b339b, GPL-3.0; on in vodka with no switch), whose author says: "I don't know how
/// this looks on a console".
///
/// The haze is traced at an eighth of the screen's size each way, and these two programs build a
/// picture of twice that from it over four frames: one texel of four is new each frame, the
/// others are history, held within two standard deviations of the 20 new texels around them.
/// Beside a light beam those are both bright and dark, so the bound is wide, and a texel without
/// a sample of its own takes the history whole: a moving beam leaves where it stood as dots
/// along its edges. With the switch the bound is one deviation (six channels: `v_add_f32 d, 0,
/// s` for `s + s` below the mean, `v_fmac_f32 d, 1.0, s` for `2.0` above it) and such a texel
/// takes half of the history (the inline constant 1.0 of a `v_cndmask_b32`'s second word made
/// 0.5). Author's measure, one scene: grain 5.6 -> 4.0, GPU time equal. Keyed per program
/// ([`rules_for`] takes the rules that apply), so the switch re-translates these two only.
const HAZE_TIGHT_HISTORY: &[Code] = &[
    // CS_ReconstructRaymarchClassifiedNoAlpha 982f3cccd5c04294.
    haze(16640, 0xf0be_87b0_bd37_d69e, 0x25c4, &[0x065C_3680]), // v_add_f32 v46, 0, v27 (was v27 + v27)
    haze(16640, 0xf0be_87b0_bd37_d69e, 0x25c8, &[0x563C_36F2]), // v_fmac_f32 v30, 1.0, v27 (was 2.0)
    haze(16640, 0xf0be_87b0_bd37_d69e, 0x25dc, &[0x5650_34F2]), // v_fmac_f32 v40, 1.0, v26 (was 2.0)
    haze(16640, 0xf0be_87b0_bd37_d69e, 0x25f8, &[0x0652_3880]), // v_add_f32 v41, 0, v28 (was v28 + v28)
    haze(16640, 0xf0be_87b0_bd37_d69e, 0x25fc, &[0x564C_38F2]), // v_fmac_f32 v38, 1.0, v28 (was 2.0)
    haze(16640, 0xf0be_87b0_bd37_d69e, 0x261c, &[0x0652_3480]), // v_add_f32 v41, 0, v26 (was v26 + v26)
    haze(16640, 0xf0be_87b0_bd37_d69e, 0x269c, &[0x0638_2A80]), // v_add_f32 v28, 0, v21 (was v21 + v21)
    haze(16640, 0xf0be_87b0_bd37_d69e, 0x26a4, &[0x564E_2AF2]), // v_fmac_f32 v39, 1.0, v21 (was 2.0)
    haze(16640, 0xf0be_87b0_bd37_d69e, 0x26ac, &[0x063A_2880]), // v_add_f32 v29, 0, v20 (was v20 + v20)
    haze(16640, 0xf0be_87b0_bd37_d69e, 0x26bc, &[0x5654_28F2]), // v_fmac_f32 v42, 1.0, v20 (was 2.0)
    haze(16640, 0xf0be_87b0_bd37_d69e, 0x26c8, &[0x0644_2C80]), // v_add_f32 v34, 0, v22 (was v22 + v22)
    haze(16640, 0xf0be_87b0_bd37_d69e, 0x26d4, &[0x5656_2CF2]), // v_fmac_f32 v43, 1.0, v22 (was 2.0)
    haze(16640, 0xf0be_87b0_bd37_d69e, 0x26f0, &[0x0002_34F0]), // 0.5 of the history (was 1.0): v_cndmask_b32 +0x26ec's second word
    // CS_ReconstructRaymarchClassifiedFull d9978c76c746d809.
    haze(18368, 0xdff4_546b_752d_2394, 0x2a24, &[0x0692_4480]), // v_add_f32 v73, 0, v34 (was v34 + v34)
    haze(18368, 0xdff4_546b_752d_2394, 0x2a28, &[0x568C_44F2]), // v_fmac_f32 v70, 1.0, v34 (was 2.0)
    haze(18368, 0xdff4_546b_752d_2394, 0x2a54, &[0x0692_4680]), // v_add_f32 v73, 0, v35 (was v35 + v35)
    haze(18368, 0xdff4_546b_752d_2394, 0x2a60, &[0x568E_46F2]), // v_fmac_f32 v71, 1.0, v35 (was 2.0)
    haze(18368, 0xdff4_546b_752d_2394, 0x2a74, &[0x0692_3C80]), // v_add_f32 v73, 0, v30 (was v30 + v30)
    haze(18368, 0xdff4_546b_752d_2394, 0x2a90, &[0x5690_3CF2]), // v_fmac_f32 v72, 1.0, v30 (was 2.0)
    haze(18368, 0xdff4_546b_752d_2394, 0x2af4, &[0x0686_3880]), // v_add_f32 v67, 0, v28 (was v28 + v28)
    haze(18368, 0xdff4_546b_752d_2394, 0x2b00, &[0x5696_38F2]), // v_fmac_f32 v75, 1.0, v28 (was 2.0)
    haze(18368, 0xdff4_546b_752d_2394, 0x2b04, &[0x0646_3480]), // v_add_f32 v35, 0, v26 (was v26 + v26)
    haze(18368, 0xdff4_546b_752d_2394, 0x2b1c, &[0x0684_3680]), // v_add_f32 v66, 0, v27 (was v27 + v27)
    haze(18368, 0xdff4_546b_752d_2394, 0x2b20, &[0x5694_36F2]), // v_fmac_f32 v74, 1.0, v27 (was 2.0)
    haze(18368, 0xdff4_546b_752d_2394, 0x2b24, &[0x568A_34F2]), // v_fmac_f32 v69, 1.0, v26 (was 2.0)
    haze(18368, 0xdff4_546b_752d_2394, 0x2b44, &[0x0002_3CF0]), // 0.5 of the history (was 1.0): v_cndmask_b32 +0x2b40's second word
];

fn haze_tight_history() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| {
        std::env::var("LARP_HAZE_TIGHT_HISTORY")
            .is_ok_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "on" | "true" | "yes"))
    })
}

/// `LARP_RT_SHADOW_DENOISE_FIX` (off unless `1`, `on`, `true` or `yes`; changes the shipped
/// picture, so an option): the local-light shadow denoiser's 3x3 sum divided by 9. The fix is
/// PengVIn's (`rt_shadow_denoise.rs`, GPL-3.0-or-later; Hufflez's Linux build adds the same
/// `* 1/9` in SPIR-V), written again for this title's code, whose two programs are laid out
/// differently from the code PengVIn's words are for.
///
/// CS_DenoiseShadowMaskPoissonDisc (`b1eb5db361c10621`) and its Packed twin (`c07823591d4c66c0`)
/// run only with RT local shadows on. Each 8x8 tile is one wave64; the lanes of a tile that
/// passes a gate (tile class above 10.0 and no penumbra: `s_and_saveexec_b64 s[2:3]` at
/// +0x2240 / +0x220c, its `s_cbranch_execz` to +0x241c / +0x23e4) sum their own linear shadow
/// and eight neighbours' (eight `v_readlane_b32` waterfalls and eight `v_add_f32`), and the sum
/// is never divided by 9. Every lane then stores `(penumbra << 6) | u32(sqrt(v) * 63 + 0.5)` in
/// the 8-bit atlas: a lit sum gives sqrt(9) * 63 = 189, which runs out of the six shadow bits
/// into the two penumbra bits, and every reader decodes `& 63`: banded local-light shadows.
///
/// The sum's last add (`v_add_f32 v5, v11, v0`, +0x2418 / +0x23e0) becomes an `s_branch` to a
/// tail in the `s_code_end` padding behind the program's data (+0x24bc / +0x2484): the add,
/// `v_mul_f32 v5, 1/9, v5` and an `s_branch` back behind the add. Only the summed lanes run it
/// (the gate's `execz` lands behind the add). Keyed per program by the length and FNV-1a of the
/// whole code ([`rules_for`] takes the rules that apply), so the switch re-translates these two
/// only; any other code (another game version) keeps its program as it is.
const RT_SHADOW_DENOISE: &[Code] = &[
    // CS_DenoiseShadowMaskPoissonDisc_e4fc30f2_Wrapped b1eb5db361c10621.
    Code { len: 9536, fnv: 0xb4e6_f7a4_f66f_a67a, every_host: true, from: 0x2418, to: 0x241c, words: &[0xBF82_0028] },
    Code { len: 9536, fnv: 0xb4e6_f7a4_f66f_a67a, every_host: true, from: 0x24bc, to: 0x24cc, words: &DENOISE_TAIL },
    // CS_DenoiseShadowMaskPoissonDiscPacked_e4fc30f2_Wrapped c07823591d4c66c0.
    Code { len: 9536, fnv: 0xc068_29c0_7137_5be2, every_host: true, from: 0x23e0, to: 0x23e4, words: &[0xBF82_0028] },
    Code { len: 9536, fnv: 0xc068_29c0_7137_5be2, every_host: true, from: 0x2484, to: 0x2494, words: &DENOISE_TAIL },
];

/// [`RT_SHADOW_DENOISE`]'s tail, the same in both programs: `v_add_f32 v5, v11, v0` (the add it
/// moves), `v_mul_f32 v5, lit, v5` with the literal 1/9, `s_branch` 44 words back (behind the
/// add). The jump to it is `s_branch` 40 words on (`0xBF82_0028`).
const DENOISE_TAIL: [u32; 4] = [0x060A_010B, 0x100A_0AFF, 0x3DE3_8E39, 0xBF82_FFD4];

fn rt_shadow_denoise_fix() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| {
        std::env::var("LARP_RT_SHADOW_DENOISE_FIX")
            .is_ok_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "on" | "true" | "yes"))
    })
}

const S_NOP: u32 = 0xBF80_0000;

/// `LARP_SHADOW_CLASSIFY_FIX` (off unless `1`, `on`, `true` or `yes`; rewrites title code, so an
/// option): the four tiled shadow classifiers keep their group's tile lists whole when the
/// group's thread 0, or a whole console wave of the group, has no live tile. Ported from Vertex
/// v3.2.4 (git.gtahub.st/proneon/Vertex, GPL-3.0-or-later) `by_hash/code.rs`, which took it
/// from recompdev/tequila / larp-more-better v0.6.3 (GPL-3.0-or-later); the words are theirs,
/// checked here against this title's code (the offsets and the words they replace below).
///
/// CS_CalcRasterClassificationListCounts (`eae3498e6553afa8`, code 4864 B), its RT twin
/// CS_CalcRTClassificationListCounts (`67353810417f6c19`, 4800 B), and the two programs that
/// write the lists from those counts, CS_WriteRasterClassificationResults (`b8f3f7979d6bbc50`,
/// 4544 B) and CS_WriteRTClassificationResults (`4e9b58cc637d9272`, 4544 B), run one group of
/// 25 console waves over the 16x16 tiles of the shadow mask. In the title's code:
/// - a wave whose lanes have no live tile leaves at once (`v_cmpx_eq_u32 exec, -1, v3` and
///   `s_cbranch_execz` to the end, 0x138 in eae3), before the group barriers the other waves
///   meet at;
/// - thread 0 alone clears the group's LDS counters (`v_cmp_eq_u32 vcc, 0, v0` and
///   `s_and_saveexec_b64 s[0:1], vcc` under the wave's EXEC, 0x278-0x290), so a group whose
///   thread 0 is a lane off the grid (the right-hand padding of a dynamic-resolution tile grid)
///   counts on whatever LDS held;
/// - after the counts thread 0 alone sums them and writes the group's offsets
///   (`s_and_saveexec_b64 s[0:1], vcc` at 0xfb4, `s_and_saveexec_b64 s[4:5], vcc` at 0xfc0 in
///   b8f3), again only if thread 0 is live.
/// Missing or doubled 16x16 shadow tiles follow (the "tree squares" at a draw scale below 100 %).
///
/// The replacement: the early-out is an `s_nop` (the empty wave goes on to the barriers with
/// an empty EXEC); `vcc` is thread 0 of the whole wave (`s_or_saveexec_b64 s[0:1], -1`, the
/// compare, `s_mov_b64 exec, vcc`), so thread 0 clears the counters whether or not it is live;
/// the same `vcc` is EXEC for the sum (`s_mov_b64 exec, vcc`, the old EXEC kept where the
/// title's `saveexec` put it). In the count programs each wave's first live lane also writes
/// 64 to a live mark (LDS 0xc40, cleared with the counters), and thread 0 writes the group's
/// results only when some wave of the group set it (`ds_read_b32` of the mark,
/// `v_cmpx_ne_u32 exec, 0, v0`, `s_cbranch_execz` to the end), as the title writes nothing for
/// a group with no live tile. Branch targets stay the title's (the end, the label after the
/// clear); the words moved keep their order. Keyed per program by the length and FNV-1a of the
/// whole code ([`rules_for`] takes the rules that apply), so the switch re-translates these four
/// only.
const SHADOW_CLASSIFY: &[Code] = &[
    // CS_CalcRasterClassificationListCounts eae3498e6553afa8.
    Code { len: 4864, fnv: 0x42c4_d6d2_d42c_eca5, every_host: true, from: 0x138, to: 0x13c, words: &[S_NOP] },
    Code { len: 4864, fnv: 0x42c4_d6d2_d42c_eca5, every_host: true, from: 0x278, to: 0x2b0, words: &CLASSIFY_CLEAR_COUNTS },
    Code { len: 4864, fnv: 0x42c4_d6d2_d42c_eca5, every_host: true, from: 0xf44, to: 0xf48, words: &[CLASSIFY_LIVE_MARK] },
    Code { len: 4864, fnv: 0x42c4_d6d2_d42c_eca5, every_host: true, from: 0xf74, to: 0xf98, words: &CLASSIFY_COUNT_STORE },
    Code { len: 4864, fnv: 0x42c4_d6d2_d42c_eca5, every_host: true, from: 0xfb0, to: 0xfbc, words: &CLASSIFY_SUM_EXEC },
    Code { len: 4864, fnv: 0x42c4_d6d2_d42c_eca5, every_host: true, from: 0x102c, to: 0x1044, words: &CLASSIFY_WRITE_IF_LIVE },
    // CS_CalcRTClassificationListCounts 67353810417f6c19: the same code 0x10 bytes earlier after
    // 0x138.
    Code { len: 4800, fnv: 0xf674_d57a_15df_1e2c, every_host: true, from: 0x138, to: 0x13c, words: &[S_NOP] },
    Code { len: 4800, fnv: 0xf674_d57a_15df_1e2c, every_host: true, from: 0x268, to: 0x2a0, words: &CLASSIFY_CLEAR_COUNTS },
    Code { len: 4800, fnv: 0xf674_d57a_15df_1e2c, every_host: true, from: 0xf34, to: 0xf38, words: &[CLASSIFY_LIVE_MARK] },
    Code { len: 4800, fnv: 0xf674_d57a_15df_1e2c, every_host: true, from: 0xf64, to: 0xf88, words: &CLASSIFY_COUNT_STORE },
    Code { len: 4800, fnv: 0xf674_d57a_15df_1e2c, every_host: true, from: 0xfa0, to: 0xfac, words: &CLASSIFY_SUM_EXEC },
    Code { len: 4800, fnv: 0xf674_d57a_15df_1e2c, every_host: true, from: 0x101c, to: 0x1034, words: &CLASSIFY_WRITE_IF_LIVE },
    // CS_WriteRasterClassificationResults b8f3f7979d6bbc50.
    Code { len: 4544, fnv: 0xd906_e19b_df67_973c, every_host: true, from: 0x134, to: 0x138, words: &[S_NOP] },
    Code { len: 4544, fnv: 0xd906_e19b_df67_973c, every_host: true, from: 0x274, to: 0x2ac, words: &CLASSIFY_CLEAR_RESULTS },
    Code {
        len: 4544,
        fnv: 0xd906_e19b_df67_973c,
        every_host: true,
        from: 0xfc0,
        to: 0xfd8,
        // s_mov_b64 s[4:5], exec; s_mov_b64 exec, vcc; s_cbranch_execz (the title's 0x1054);
        // s_load_dwordx4 s[0:3], s[16:17], 0x40; s_mov_b32 s9, 0
        words: &[0xBE84_047E, 0xBEFE_046A, 0xBF88_0022, 0xF408_0008, 0xFA00_0040, 0xBE89_0380],
    },
    // CS_WriteRTClassificationResults 4e9b58cc637d9272: the same code 0x10 bytes earlier after
    // 0x134, s13 for s9.
    Code { len: 4544, fnv: 0x4fdb_e2f0_c8d3_ea21, every_host: true, from: 0x134, to: 0x138, words: &[S_NOP] },
    Code { len: 4544, fnv: 0x4fdb_e2f0_c8d3_ea21, every_host: true, from: 0x264, to: 0x29c, words: &CLASSIFY_CLEAR_RESULTS },
    Code {
        len: 4544,
        fnv: 0x4fdb_e2f0_c8d3_ea21,
        every_host: true,
        from: 0xfb0,
        to: 0xfc8,
        // as b8f3's, to the title's 0x1044, and s_mov_b32 s13, 0
        words: &[0xBE84_047E, 0xBEFE_046A, 0xBF88_0022, 0xF408_0008, 0xFA00_0040, 0xBE8D_0380],
    },
];

/// [`SHADOW_CLASSIFY`] in the count programs, at the thread-0 clear: the title's
/// `v_lshl_or_b32 v2, 1, v3, v1` and `v_cndmask_b32 v1, v1, v2, s[0:1]` first (they read
/// s[0:1] before the save below writes it), then `s_or_saveexec_b64 s[0:1], -1`,
/// `v_cmp_eq_u32 vcc, 0, v0`, `s_mov_b64 exec, vcc`, `s_cbranch_execz` (the title's label after
/// the clear), and v2-v5 = 0x400, 0x800, 0xc00, 0 for the clear's addresses and value (the
/// title's three literals made as 0x400 and two adds, to fit).
const CLASSIFY_CLEAR_COUNTS: [u32; 13] = [
    0xD76F_0002, 0x0406_0681, 0xD501_0001, 0x0002_0501, 0xBE80_25C1, 0x7D84_0080, 0xBEFE_046A,
    0xBF88_0326, 0x7E04_02FF, 0x0000_0400, 0x4A06_0502, 0x4A08_0702, 0x7E0A_0280,
];
/// The same in the write programs, with their registers (v4-v6 for v1-v3, v5-v8 for v2-v5).
const CLASSIFY_CLEAR_RESULTS: [u32; 13] = [
    0xD76F_0006, 0x0412_0A81, 0xD501_0004, 0x0002_0D04, 0xBE80_25C1, 0x7D84_0080, 0xBEFE_046A,
    0xBF88_0326, 0x7E0A_02FF, 0x0000_0400, 0x4A0C_0B05, 0x4A0E_0D05, 0x7E10_0280,
];
/// `v_mov_b32 v4, 64` in the title's `s_nop` before the count loop: the live mark's address
/// base and value.
const CLASSIFY_LIVE_MARK: u32 = 0x7E08_02C0;
/// The count loop's store by each wave's first live lane: the title's `s_lshl_b32 s4, s5, 5`,
/// `s_bcnt1_i32_b64 s0, s[0:1]`, `v_add_lshl_u32 v2, v0, s4, 2`, `v_mov_b32 v3, s0` and
/// `ds_write_b32 v2, v3` one word earlier (into the title's `s_nop`), then
/// `ds_write_b32 v4, v4 offset:3072`: the live mark.
const CLASSIFY_COUNT_STORE: [u32; 9] = [
    0x8F04_8505, 0xBE80_1000, 0xD747_0002, 0x0208_0900, 0x7E06_0200, 0xD834_0000, 0x0000_0302,
    0xD834_0C00, 0x0000_0404,
];
/// The sum's EXEC: `s_mov_b64 s[0:1], exec`, `s_mov_b64 exec, vcc` and `s_cbranch_execz` to the
/// program's end (in place of `v_mov_b32 v0, 0`, `s_and_saveexec_b64 s[0:1], vcc` and the
/// branch to the title's results test, which only thread 0's wave passes).
const CLASSIFY_SUM_EXEC: [u32; 3] = [0xBE80_047E, 0xBEFE_046A, 0xBF88_00A1];
/// The results test: `ds_read_b32 v0, v1 offset:3040` (the live mark: v1 is 0x60 after the
/// sum's last round), `s_waitcnt lgkmcnt(0)`, `v_cmpx_ne_u32 exec, 0, v0`, `s_cbranch_execz`
/// to the end, and `s_movk_i32 s4, 0xc80` (the title's `s_add_u32 s4, lit(0xc80), 0`).
const CLASSIFY_WRITE_IF_LIVE: [u32; 6] = [0xD8D8_0BE0, 0x0000_0001, 0xBF8C_C07F, 0x7DAA_0080, 0xBF88_0080, 0xB004_0C80];

fn shadow_classify_fix() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| {
        std::env::var("LARP_SHADOW_CLASSIFY_FIX")
            .is_ok_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "on" | "true" | "yes"))
    })
}

/// `LARP_REFLECTION_FULL_RES` (on unless `0`, `off` or `false`): the reflections' temporal resolves
/// and spatial filters made right for reflections traced at the screen's resolution
/// (`global_illumination_quality` ultra, which no console runs): dark lines every 8 render pixels
/// on every reflective surface (the resolves' LDS cache of texels holds 8 x 8 where a group reads
/// 12 x 12) and the right and lower halves of the screen never filtered (the filters run a
/// quarter of their tiles), so their reflections stay stale. The rules and where they come from:
/// [`REFLECTIONS`] (`by_hash/reflections.rs`), the LDS they take: [`LDS_BYTES`]. At the console's
/// half resolution each runs the title's code (the tests in `by_hash/reflection_tests.rs`), so
/// on by default; `=0` gives the title's code back at Ultra too (keyed per program).
const REFLECTIONS: &[Code] = include!("by_hash/reflections.rs");

/// `LARP_WATER_FULL_RES` (on unless `0`, `off` or `false`): the water reflections' second temporal
/// resolve made right for reflections traced at the screen's resolution: four groups a tile, the
/// history candidates whole, each pixel stored once. The rules and where they come from:
/// [`WATER_RESOLVE`] (`by_hash/water_resolve.rs`). The title's dispatch at full resolution reads
/// a record it leaves empty: the renderer runs it from the full-size one (`csr-pc`
/// `render/water_record.rs`, `LARP_WATER_FULL_RECORD`). At half resolution the title's code.
const WATER_RESOLVE: &[Code] = include!("by_hash/water_resolve.rs");

/// `LARP_SHADOW_ATLAS_LAYOUT` (off unless `1`, `on`, `true` or `yes`; changes the picture at a setting
/// above the console's, so an option): the local RT shadows' atlas in one layout for all its nine
/// programs. At `rt_local_shadows` medium and above the constant-cost path writes 8x8 tiles of bytes
/// as `min(class, 3) << 6 | round(63 sqrt(v))` and reads them back so, while the tiled lighting reads
/// a byte as a plain visibility, byte / 255: a fully shadowed pixel (class 3, value 0: 0xC0) is lit
/// at 192/255, and only the 16x16 blocks whose table entry is 0 stay dark (issue #2806 there). With
/// the switch every writer and reader of the atlas takes `round(63 sqrt(v)) << 2 | min(class, 3)`,
/// which the lighting reads to within 3/255 of sqrt(v): the two translated writers that store the
/// value alone by [`SHADOW_ATLAS`] (`by_hash/shadow_atlas.rs`), the seven others by the lowering
/// ([`SHADOW_ATLAS_LAYOUT`], `lower::Lower::shadow_atlas_read` and `shadow_atlas_write`). All nine
/// or none: one switch for both. From larp-more-better v0.8.1 by REA (`by_hash.rs`
/// `SHADOW_ATLAS_LAYOUT`, `lower.rs` `shadow_atlas_read_kind` / `shadow_atlas_write_match`) and
/// tequila, after Vodka by skuza (all GPL-3.0-or-later), where the seven were replacement shaders.
const SHADOW_ATLAS: &[Code] = include!("by_hash/shadow_atlas.rs");

/// The seven programs of [`SHADOW_ATLAS`]'s path whose atlas stores and reads the lowering rewrites
/// (`Lowering::shadow_atlas`), by hash. Found, by larp-more-better and Vodka, by the instructions
/// the layout is made of in every compute program the title built at that setting: the store
/// `v_fma_f32 x, 63.0, sqrt, 0.5` / `v_cvt_u32_f32` / `v_lshl_or_b32 d, class, 6, x` and the read
/// `v_and_b32 v, 63, b` / `v_bfe_u32 c, b, 6, 2` (`tests/shadow_atlas_on.rs` counts them in each).
const SHADOW_ATLAS_LAYOUT: &[u64] = &[
    0x002e_93a6_cc2a_a355, // local light shadow trace, 1/2 rate
    0x07c9_3bfb_77fe_cebb, // local light shadow trace, packed
    0x0e64_f14f_ae06_0d04, // local light shadow trace, 1/4 rate
    0x96cc_b14e_f981_fd85, // local light shadow trace, 1/8 rate
    0xdbdb_f362_9872_7135, // local light shadow trace, full rate
    0xb1eb_5db3_61c1_0621, // CS_DenoiseShadowMaskPoissonDisc
    0xc078_2359_1d4c_66c0, // CS_DenoiseShadowMaskPoissonDiscPacked
];

fn shadow_atlas_layout() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| {
        std::env::var("LARP_SHADOW_ATLAS_LAYOUT")
            .is_ok_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "on" | "true" | "yes"))
    })
}

/// `true` unless the switch is `0`, `off` or `false`.
fn on_unless_off(name: &str) -> bool {
    !std::env::var(name).is_ok_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "0" | "off" | "false"))
}

fn reflections_full_res() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| on_unless_off("LARP_REFLECTION_FULL_RES"))
}

fn water_full_res() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| on_unless_off("LARP_WATER_FULL_RES"))
}

/// Group memory a program's replaced code takes beyond what its header allocates, keyed by the
/// same (length, FNV-1a) as [`Code`]: (length, FNV-1a, bytes). With [`REFLECTIONS`] alone: off
/// with it.
const LDS_BYTES: &[(usize, u64, u32)] = include!("by_hash/lds_bytes.rs");

fn lds_rule(len: usize, fnv: u64) -> Option<u32> {
    LDS_BYTES.iter().find(|e| e.0 == len && e.1 == fnv).filter(|_| reflections_full_res()).map(|e| e.2)
}

/// The group memory of a compute program in bytes: its header's (`cs`), or [`LDS_BYTES`]'s for
/// code whose replacement keeps more there. `code`: the program's GFX10 code as stored.
pub(super) fn lds_bytes(code: &[u8], cs: &crate::native::ComputeIo) -> u32 {
    if !LDS_BYTES.iter().any(|e| e.0 == code.len()) {
        return cs.lds_bytes();
    }
    lds_rule(code.len(), code_key(code)).map_or_else(|| cs.lds_bytes(), |bytes| bytes.max(cs.lds_bytes()))
}

/// The rules of [`CODE`] for a program's GFX10 code as stored, on this host, in the table's
/// order: a program may have several, each a stretch of its own.
fn code_rules(code: &[u8]) -> impl Iterator<Item = &'static Code> {
    let (len, fnv) = (code.len(), code_key(code));
    CODE.iter()
        .chain(SUN_TILE_PACK.iter().filter(|_| sun_tile_pack()))
        .chain(HAZE_TIGHT_HISTORY.iter().filter(|_| haze_tight_history()))
        .chain(RT_SHADOW_DENOISE.iter().filter(|_| rt_shadow_denoise_fix()))
        .chain(SHADOW_CLASSIFY.iter().filter(|_| shadow_classify_fix()))
        .chain(REFLECTIONS.iter().filter(|_| reflections_full_res()))
        .chain(WATER_RESOLVE.iter().filter(|_| water_full_res()))
        .chain(SHADOW_ATLAS.iter().filter(|_| shadow_atlas_layout()))
        .filter(|r| r.every_host || super::host_uses_wave32())
        .filter(move |r| r.len == len && r.fnv == fnv)
}

/// `code` (a program's GFX10 code as stored) with what [`CODE`] replaces in that program on
/// this host.
pub(crate) fn replace_code(code: &mut [u8]) {
    let rules: Vec<&Code> = code_rules(code).collect();
    for rule in rules {
        let words = rule.words.iter().copied().chain(std::iter::repeat(S_NOP));
        for (at, word) in (rule.from..rule.to).step_by(4).zip(words) {
            code[at..at + 4].copy_from_slice(&word.to_le_bytes());
        }
    }
}

/// The FNV-1a (64-bit) of a program's code as stored: with the code's length, the key of a
/// [`Code`] rule.
pub fn code_key(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h, &b| {
        (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3)
    })
}

/// What is overridden for one program. The default overrides nothing.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct Rules {
    /// `ds_swizzle_b32` gives 0 for a source lane outside EXEC, as the ISA has it (the
    /// instruction reads `thread_valid[j] ? data[j] : 0`), where every lane of the wave walks
    /// the code and EXEC is each lane's guard. Without the rule a swizzle reads whatever the
    /// source lane's register holds.
    pub swizzle_exec: bool,
    /// Registers whose values coming into a join over one of its edges the console never
    /// reads ([`Unread`]): the lowering takes those edges for dead (`Lower::live_edges`), so a
    /// value without a host form there stops nothing. The entry's comment says why no lane
    /// that comes that way reads them.
    pub unread: &'static [Unread],
}

/// Registers no lane carries to a read over one edge into a join: the join's and the
/// predecessor's block, each by the offset of its first instruction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Unread {
    pub join: usize,
    pub from: usize,
    pub regs: &'static [Reg],
}

/// (code hash, the saved container and the program's name, what is overridden).
const TABLE: &[(u64, &str, Rules)] = include!("by_hash/rules.rs");

/// The key of the program in `c`: see the module notes. None without a `DXIL` part.
fn key(c: &Container) -> Option<u64> {
    let code = c.part(FourCC::DXIL)?.data;
    let hash = blake3::hash(code);
    let mut first = [0u8; 8];
    first.copy_from_slice(&hash.as_bytes()[..8]);
    Some(u64::from_be_bytes(first))
}

/// The rules of the program in `c`.
pub(super) fn rules(c: &Container) -> Rules {
    let Some(key) = key(c) else {
        return Rules::default();
    };
    let Some(row) = TABLE.iter().find(|row| row.0 == key) else {
        return Rules::default();
    };
    row.2
}

thread_local! {
    /// The rules of the program being emitted on this thread ([`enter`]).
    static CURRENT: std::cell::Cell<Rules> =
        const { std::cell::Cell::new(Rules { swizzle_exec: false, unread: &[] }) };
}

/// Restores the rules that held before [`enter`] when dropped.
pub(super) struct Entered(Rules);

impl Drop for Entered {
    fn drop(&mut self) {
        CURRENT.set(self.0);
    }
}

/// Makes `rules` the current ones on this thread until the result is dropped: the lowering
/// reads them ([`current`]) for every form of the program it tries.
pub(super) fn enter(rules: Rules) -> Entered {
    Entered(CURRENT.replace(rules))
}

/// The rules of the program being emitted on this thread; none outside [`enter`].
pub(super) fn current() -> Rules {
    CURRENT.get()
}

thread_local! {
    /// The hash of the program being emitted on this thread ([`enter_hash`]).
    static HASH: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// Restores the hash that held before [`enter_hash`] when dropped.
pub(super) struct EnteredHash(u64);

impl Drop for EnteredHash {
    fn drop(&mut self) {
        HASH.set(self.0);
    }
}

/// Makes `hash` ([`hash`]) the current program's on this thread until the result is dropped.
pub(super) fn enter_hash(hash: u64) -> EnteredHash {
    EnteredHash(HASH.replace(hash))
}

/// The hash of the program being emitted on this thread; 0 outside [`enter_hash`].
pub(super) fn current_hash() -> u64 {
    HASH.get()
}

/// `LARP_WATER_UNWRITTEN` (off unless `1`, `on`, `true` or `yes`; a picture option, the title's
/// code lacks the check): CS_TemporalResolve2_Water's two five-tap fallback searches test the ray
/// ID's invalid bit (29, which the no-ray sentinel also sets) before they take a neighbour's
/// reflected light, as the centre tap and all 85 guided neighbours do (their first `v_and_b32` at
/// +0x5f8). A ray that missed leaves its texel unwritten, which near water at night can be bright:
/// fringes along the shore. Check against console footage before it could be a default. From
/// vodka (TibixDev, larp-amd PR #720, d13781ef; vodka 0.7.1), GPL-3.0-or-later; the lowering is
/// `Lower::water_ray_valid`. Keyed for this one program only ([`rules_for`]), and in the pack's
/// key ([`crate::SWITCHES`]).
/// With `LARP_WATER_FULL_RES` ([`WATER_RESOLVE`]'s words, in place) the fallback loads stay where
/// they are: none of those words is one of them, so both apply to the program.
const WATER_RESOLVE_HASH: u64 = 0x9a33_a94e_2820_9a2f;
/// The fallback taps' radiance loads, byte offsets in [`WATER_RESOLVE_HASH`]'s code.
const WATER_FALLBACK_LOADS: &[usize] = &[
    0x12244, 0x12294, 0x122d0, 0x12314, 0x1236c, // the first search
    0x1246c, 0x124bc, 0x124f8, 0x1253c, 0x12594, // the second
];
/// (root table slot, dword in the table), as [`super::lower`]'s `table_place` gives them: the
/// reflected light's texture and the ray ID's.
const WATER_RADIANCE: (u8, u32) = (1, 13 * 8);
const WATER_RAY_ID: (u8, u32) = (1, 6 * 8);
/// The ray ID's invalid bit.
pub(super) const WATER_REJECT_BIT: u32 = 1 << 29;

fn water_unwritten() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| {
        std::env::var("LARP_WATER_UNWRITTEN")
            .is_ok_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "on" | "true" | "yes"))
    })
}

/// Whether a load of the table place `place` in program `hash` reads the ray ID (with the switch).
pub(super) fn water_ray_load(hash: u64, place: Option<(u8, u32)>) -> bool {
    water_unwritten() && hash == WATER_RESOLVE_HASH && place == Some(WATER_RAY_ID)
}

/// Whether the load at `offset` of program `hash` is a fallback tap's (with the switch).
pub(super) fn water_fallback_load(hash: u64, offset: usize) -> bool {
    water_unwritten() && is_water_fallback_load(hash, offset)
}

fn is_water_fallback_load(hash: u64, offset: usize) -> bool {
    hash == WATER_RESOLVE_HASH && WATER_FALLBACK_LOADS.contains(&offset)
}

/// The ray ID's place, if the light is read from its own place and the same table holds the ray
/// ID's texture view.
pub(super) fn water_ray_view(
    radiance: Option<(u8, u32)>,
    user_data: u8,
    used: &[crate::native::UsedResource],
) -> Option<(u8, u32)> {
    use crate::native::{ResourceType, RootType};
    (radiance == Some(WATER_RADIANCE)
        && used.iter().any(|u| {
            u.root == RootType::Table
                && u.kind == ResourceType::Srv
                && u.user_data == user_data
                && (u.slot, u.table_offset_dwords) == WATER_RAY_ID
                && u.dwords == 8
        }))
    .then_some(WATER_RAY_ID)
}

/// What [`rules_for`] takes of [`WATER_RESOLVE_HASH`]'s check.
fn feed_water_fallback(f: &mut Feed) {
    f.u32(WATER_REJECT_BIT);
    for (slot, dword) in [WATER_RADIANCE, WATER_RAY_ID] {
        f.u8(slot);
        f.u32(dword);
    }
    f.list(WATER_FALLBACK_LOADS, |f, &offset| f.usize(offset));
}

/// What is done differently for a program.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Rule {
    /// A console wave64 compute program whose thread group is one console wave, on a host of
    /// 32-lane waves: the program as it is, with the per-lane branches around its cross-lane
    /// code taken by the whole console wave (`widen` in the parent module) and the two host
    /// waves exchanging through group memory – before the forms that leave skips out and
    /// before any approximate form. For a program whose wave is its unit of work (a tile, a probe):
    /// each half-wave on its own would compute half-tile results.
    WaveWide,
    /// A console wave64 compute program on a host of 32-lane waves: before any other form
    /// for such a host, the program as the console runs it with every thread carrying two
    /// console lanes (`lane_pairs` in the parent module). A host wave then is a whole console
    /// wave and gives the wave-wide values itself: no group barrier between host waves, and
    /// no group memory but the dword the host waves count themselves with, or in a group of
    /// one console wave the program's own. The entry's comment names the wave-wide
    /// values and why each half-wave's own would be wrong.
    LanePairs,
    /// A console wave64 compute program whose thread group is one console wave, on a host of
    /// 32-lane waves: before any approximate form, the program as the console runs it. The
    /// per-lane branches around its wave-wide values are taken by the whole console wave
    /// (`widen` in the parent module, on the program with every skip left in), and the two
    /// host waves exchange those values through group memory. The entry's comment names the
    /// wave-wide values and why each half-wave's own would be wrong.
    ///
    /// Unlike [`Rule::WaveWide`] it is tried after the exact forms, with the resources
    /// (waterfall proofs) tracked on the per-lane form of the program and with the lowering's
    /// rules for console branches (`lower::with_console_branches`: lane loops kept whole in
    /// their regions, values made of scalars read without an exchange).
    ConsoleBranches,
    /// A console wave64 compute program whose thread group is one console wave, on a host of
    /// 32-lane waves: the program as it is, with the per-lane branches around its cross-lane
    /// code taken by the whole console wave (`widen` in the parent module) and the two host
    /// waves exchanging through group memory – before the forms that leave skips out and
    /// before any approximate form – and its first-lane reads of values made of scalars alone
    /// given as what each thread's scalars make (`lower::with_made`, `made`), with no
    /// exchange. For a program whose wave is its unit of work: each half-wave on its own would
    /// compute half-wave results.
    ///
    /// Not `emit`'s own wave-wide form, which starts from the program with its skips left
    /// out: there a wave with no lane in EXEC walks into loops the console never enters with
    /// EXEC empty, and a loop left by a VCC test (`s_cbranch_vccz` back while no lane's compare
    /// holds) never ends, since no lane's compare can hold. It runs to the iteration limit
    /// with every group barrier inside it, which is what stood on the card in four runs
    /// (`ptfx_CS_lightAtlas_Sprite`, 0x3898..0x612c, entered with the skip at 0x377c gone).
    WaveWideMade,
    /// A console wave64 compute program on a host of 32-lane waves whose only wave-wide values
    /// are the allocation idiom's (`lower::wave_local` proves it, or the rule does nothing):
    /// before any other form, each host wave as a wave of its own (`lower::with_local_waves`).
    /// Each host wave counts its own lanes and reserves its own slots with its own atomic add:
    /// no group barrier and no group memory but the dword the host waves count themselves with.
    /// For a program whose first form translates, with the two host waves exchanging lane masks
    /// and the reservation's base through group memory, and loses one host wave's slots on a
    /// host: the entry's comment says what was seen.
    LocalWaves,
}

const WHOLE: &[(u64, Rule)] = include!("by_hash/whole.rs");

/// Programs whose LDS reads stay inside the group's memory in the lanes outside EXEC
/// (`lower::with_idle_lds_reads`). Each of them runs on a host of 32-lane waves in a form that
/// leaves skips or early-outs out, so that every lane walks to the group barriers its LDS
/// accesses need; the lanes the console keeps out of a region then stand at its `ds_read`s
/// with whatever their address registers last held (the places of each program with its
/// entries).
// The same holds for every program that reads LDS under a guard; the rule is by hash only so
// that the other programs' translations stay as they are.
const IDLE_LDS_READS: &[u64] = include!("by_hash/idle_lds_reads.rs");

/// Whether the program in `c` is one of [`IDLE_LDS_READS`].
pub(super) fn idle_lds_reads(c: &Container) -> bool {
    idle_lds_reads_of(hash(c))
}

fn idle_lds_reads_of(h: u64) -> bool {
    IDLE_LDS_READS.contains(&h)
}

/// Programs that are one console wave per group and keep wave-uniform data in VGPRs: the
/// lowering asks [`super::alike`] what every lane of the console wave holds alike and which
/// blocks the wave reaches together, instead of the plainer `lower::lane_uniform` and
/// `lower::all_lane_blocks`. A first-lane read of a value alike in every lane is then the
/// lane's own value (no exchange), and a branch on such values is one the wave takes
/// together (the two host waves can meet behind it).
const ALIKE: &[u64] = include!("by_hash/alike.rs");

/// Programs whose LDS is read and written in one lane-branch region that only lanes of one
/// half of the console wave enter (`lower::lds_meetings` with the lane's number): one host wave
/// holds all of them, and the halves meet before and after the region.
const HALF_WAVE_LDS: &[u64] = include!("by_hash/half_wave_lds.rs");

/// Programs whose lane reads (`v_readlane_b32` at a lane of the other host wave, in a block
/// every lane runs) that stand together in one block share their two group barriers, one LDS
/// dword each (`Lower::lane_reads`).
const BATCHED_LANE_READS: &[u64] = include!("by_hash/batched_lane_reads.rs");

/// Programs that load a 4-dword buffer view from their table only to read its record count
/// (dword 2) as a number, and use the view for nothing else (`Lower::descriptor_data`): the
/// count is the host view's size over the stride of the program's used-resource entry, as for
/// a view an instruction uses.
const COUNTED_VIEWS: &[u64] = include!("by_hash/counted_views.rs");

/// Programs whose immediate sampler is one of two constants by the branch the wave took
/// (`Lower::chosen_samplers`): each constant gets a static sampler of its own, the sample is made
/// with each at the same place and coordinates, and each channel is taken from the sample of the
/// edge the wave came into the join by. The host has no sampler handle that control flow picks
/// (neither a phi nor a select of handles), so the program does not translate otherwise. What
/// the console code does, and the places of each program: with the entries.
const CHOSEN_SAMPLERS: &[u64] = include!("by_hash/chosen_samplers.rs");

/// Programs of several console waves per group, on a host of 32-lane waves, whose LDS needs no
/// barrier beyond the console's own when each host wave runs as a wave of its own (local waves,
/// `lower::with_local_waves`): between two of the console's `s_barrier`s, every LDS dword that
/// one lane writes and another lane reads is touched only by atomics, or by one lane alone. The
/// two host waves of a console wave then keep every order the program relies on without the
/// group barriers a console wave split in two otherwise gets before its LDS accesses
/// (`lower::lds_meetings`), and the wave-wide values are the allocation idiom's, whose
/// reservation may be an atomic add on a counter in LDS (`lower::wave_local`), shared by the
/// whole group as a buffer counter is by every group. These programs' local waves reserve no
/// exchange dwords. (The host waves' own count, `wave_base`, keeps its barrier in the prologue.)
///
/// The number is the LDS the program's own arrays take, in dwords (the console allocates in
/// 512-byte steps): the dword the host waves count themselves with (`wave_base`) goes after it,
/// inside the 32 KiB a host group may have. Every form of the program gets its LDS cut to that
/// number, so the program must not reach past it: say in the entry what bounds its addresses.
const OWN_BARRIERS: &[(u64, u32)] = include!("by_hash/own_barriers.rs");

/// Pixel programs whose unordered views are all rasterizer ordered on the console (its
/// primitive-ordered section, which waits for the earlier overlapping waves before it reads
/// and writes them): every UAV handle of the program is declared rasterizer ordered
/// (`Shader::heap_handle`). What in the console code shows which views the section orders:
/// with the entries.
const ORDERED_VIEWS: &[u64] = include!("by_hash/ordered_views.rs");

/// Compute programs whose LDS atomic adds (`ds_add_u32`, `ds_add_rtn_u32`) are emitted as a
/// compare-exchange loop on the dword (`lower::Lower::lds_exchanged_add`) instead of an
/// `atomicrmw add`: the same value stored, the same old value returned, for a host driver that
/// refuses the pipeline of the program with the atomic add. What the program adds and what
/// the driver refuses: with the entries.
const EXCHANGED_ADDS: &[u64] = include!("by_hash/exchanged_adds.rs");

/// Programs whose scalar buffer reads (`s_buffer_load_dword*`) of a table's SRV at an offset
/// the code computes must stop at the title's view (`Lower::smem`): each such entry is taken
/// as a slot alone (`HostShader::slot_views`), so the host binds a raw view with the title's
/// bounds and D3D12 gives zero past it, as the console's range check does. Elsewhere the
/// entry may be served from the whole-heap view (`BYTES_IN_HEAP`), which keeps the view's
/// start but not its end. What the program reads past its view: with the entries.
const BOUNDED_SCALAR_READS: &[u64] = include!("by_hash/bounded_scalar_reads.rs");
/// Programs whose point samples through an immediate sampler that rounds (truncation bit clear)
/// move their coordinates up by half the console's grid step, so the host reads the texel the
/// console rounds to at an edge (`lower`, `point_rounds`). Each entry's comment says which
/// samples read at texel edges and what reading the texel before them breaks.
const ROUNDED_POINT_SAMPLES: &[u64] = include!("by_hash/rounded_point_samples.rs");

/// The shadow programs that read and write the packed tile list and flags (an `R32_UINT` buffer)
/// through the typed view of table 0 dword 480 (user data 4): the tile classifiers, the raster
/// classifiers and the tiled distant-shadow traces. Their typed accesses there are unsigned
/// integers ([`Lowering::uint_buffer`]), not floats (the checkered shadows of larpcity #916).
/// From clancy 8fa21c22f4 (ka1qux), after VIne-xmem 0eb13b2 (Tim-van-Oudheusden), which took
/// PR #669's three to all of them.
const UINT_TILE_LISTS: &[u64] = &[
    0x1580e5a72e54fcdf, // CS_ShadowTileSimpleClear
    0x67353810417f6c19, // CS_CalcRTClassificationListCounts
    0x4e9b58cc637d9272, // CS_WriteRTClassificationResults
    0x9991e29feaa26e3e, // CS_ShadowTileClassify
    0x7b2c3c1db2298f44, // CS_ShadowTileBalanceRTCost
    0x0c028454b58543f0, // CS_ShadowUnifiedClearRaster
    0xeae3498e6553afa8, // CS_CalcRasterClassificationListCounts
    0xb8f3f7979d6bbc50, // CS_WriteRasterClassificationResults
    0xa1b20bc47e3c9597, // CS_RTDistantShadowTrace32_Tiled
    0x17829ac71aab4e8d, // CS_RTDistantShadowTraceTemporalUpsample4X32_Tiled
    0xe8c962358d862e3f, // CS_RTDistantShadowTraceLeakPlug32_Tiled
    0xafeea48bbb9913ad, // CS_RTDistantShadowTraceLeakPlugTemporalUpsample4X32_Tiled
];

/// The tiled cascade and misc shadow programs: the tile list of [`UINT_TILE_LISTS`], and an
/// `R32_UINT` cascade view read through the typed view of table 0 dword 40
/// ([`Lowering::uint_srv`]). From clancy 8fa21c22f4.
const UINT_CASCADES: &[u64] = &[
    0x191ecaed66eea3b1, // CS_ShadowRenderTiledCascades
    0xab5455fc6abb804f, // CS_ShadowRenderTiledCascadesAlpha
    0xce79e9eba7ae0348, // CS_ShadowRenderTiledCascadesPPPC
    0xbe6ce5d849d51127, // CS_ShadowRenderTiledCascadesCB
    0xd7db57731ada919b, // CS_ShadowRenderTiledCascadesAlphaPPPC
    0x922e1d0ee1e19a85, // CS_ShadowRenderTiledCascadesAlphaCB
    0x20b78ee12ecdb57d, // CS_ShadowRenderTiledCascadesCBPPPC
    0xf133e35efed2a48a, // CS_ShadowRenderTiledCascadesAlphaCBPPPC
    0x804b342cb4b9d1e9, // CS_ShadowRenderTiledMiscCB
    0x65de113e23fa4fdd, // CS_ShadowRenderTiledMisc
    0x31d703207b51549a, // CS_ShadowRenderTiledMiscAlpha
    0x240cb516c1af0bc3, // CS_ShadowRenderTiledMiscHair
    0x1d44a723bdebbf27, // CS_ShadowRenderTiledMiscHairAlpha
    0x56f3bf2d9388e5a7, // CS_ShadowRenderTiledMiscCBPPPC
    0x466ec41d3f9d24c0, // CS_ShadowRenderTiledMiscPPPC
    0xb4b0427232707598, // CS_ShadowRenderTiledMiscHairPPPC
    0xabd7a22106898c66, // CS_ShadowRenderTiledMiscHairAlphaPPPC
    0xfa0bd10a35bfef3c, // CS_ShadowRenderTiledMiscAlphaPPPC
];

/// `Rule::WaveWide` compute programs whose cross-lane operations inside the byte-offset range
/// `[from, to)` are wave-local early-outs or wave-uniform scalar spills rather than 64-lane
/// tile reductions: on a Wave32 host, those run per host wave, while everything outside the
/// range keeps exact 64-lane `WaveWide`. Ported from skuza-oss/vodka PR #1850 (motixo,
/// 60fd1f4, unmerged upstream): the three CS_GenerateShadowMasks* programs spilled registers
/// badly on NVIDIA in hair close-ups. Opt-in here (`LARP_LOCAL_WAVE_BODY=1`; off by
/// default): the body's per-wave early-outs then decide per 32-lane half, so a half whose
/// pixels agree skips the multi-tap filtering the console runs for the whole 64-lane wave
/// when the other half disagrees. Not exact, so not on by default; only 32-lane hosts
/// (NVIDIA) are affected, and a 64-lane AMD host translates these programs as before.
const LOCAL_WAVE_BODY: &[(u64, usize, usize)] = include!("by_hash/local_wave_body.rs");

/// Programs whose loops the console bounds itself above the per-stage iteration limit
/// (`lower::Lower::iteration_limit`), with the limit their guards take instead: at least the
/// console's own count, so a guard never stops a loop before the console's own exit does.
/// The per-stage limit stays the floor; `LARP_SHADER_LOOP_CAPS=wide` stays above both.
///
/// The two atmospheric gathers of `scattering_transmittance_system`. Their march leaves on a
/// lane's 10,000th pass (136986812880cead 0x13d0 `s_cmpk_gt_i32 s63, 0x270f`; 7c1419b5888b6d38
/// 0x3114 `s_cmpk_gt_i32 s77, 0x270f`: the counter counts the wave's passes from the first, and
/// every lane marches from the first, so it is each lane's own count). The compute limit of
/// 4,096 passes ended such a lane's program at its 4,097th pass with nothing stored (the
/// readback cell or the slices and 2-D targets of the gather), which is why both had HLSL
/// replacements (shaders/replace; larpcity retired them in 4a7c61ec5a, #169, by proving the
/// march's count in `counted`). With 16,384 the march ends on the console's test. Their other
/// guarded loops: each light-word loop clears a bit a pass (32 passes at most); 7c1419's two lines
/// of shadow compares count a float up to a data value, which past 2^24 never ends on the console,
/// and there the guard now stops at 16,384 passes instead of 4,096, the same result (nothing
/// stored).
const CONSOLE_BOUNDED_LOOPS: &[(u64, u32)] = &[
    (0x1369_8681_2880_cead, 1 << 14), // CS_GatherDensityAreaForReadBack
    (0x7c14_19b5_888b_6d38, 1 << 14), // CS_Gather_Classified_4
];

fn local_wave_body() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| {
        std::env::var("LARP_LOCAL_WAVE_BODY")
            .is_ok_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "on" | "true"))
    })
}

/// The streetlamp programs' far-profile sample (`LARP_CUBE_ARRAYS`, on unless `0`, `off` or
/// `false`): the byte offset of the one `image_sample_lz` of the console's 2D-array dimension
/// that reads a cube array (`lower::array_kind`). The console has one dimension for both, and
/// the code names a cube array's texel by the face coordinates and face + 8 x slice; the
/// title's view is a cube array, so read as a 2D array the far profile gave wrong or no light
/// (distant lamp light popping at night). From vodka #1221 by way of VODKA
/// v0.8.1 and larp-more-better v0.7.0 (tequila 690eb3858e), GPL-3.0-or-later. Keyed per
/// program ([`rules_for`]), so the switch re-translates these six only.
const CUBE_ARRAYS: &[(u64, usize)] = include!("by_hash/cube_arrays.rs");

fn cube_arrays_on() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| {
        !std::env::var("LARP_CUBE_ARRAYS")
            .is_ok_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "0" | "off" | "false"))
    })
}

/// The lowering details switched on for one program. The default switches nothing on.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct Lowering {
    /// [`ALIKE`].
    pub alike: bool,
    /// [`HALF_WAVE_LDS`].
    pub halves: bool,
    /// [`BATCHED_LANE_READS`].
    pub batch: bool,
    /// [`COUNTED_VIEWS`].
    pub counted: bool,
    /// [`CHOSEN_SAMPLERS`].
    pub chosen_samplers: bool,
    /// [`OWN_BARRIERS`]: the dwords of LDS the program's own arrays take.
    pub own_barriers: Option<u32>,
    /// [`ORDERED_VIEWS`].
    pub ordered_views: bool,
    /// [`EXCHANGED_ADDS`].
    pub exchanged_adds: bool,
    /// [`BOUNDED_SCALAR_READS`].
    pub bounded_scalar_reads: bool,
    /// [`ROUNDED_POINT_SAMPLES`].
    pub rounded_points: bool,
    /// [`LOCAL_WAVE_BODY`]: byte-offset range `[from, to)` kept wave-local on Wave32 hosts.
    pub local_wave_body: Option<(usize, usize)>,
    /// Table view containing a scalar unsigned UAV: user-data index and table dword.
    pub uint_buffer: Option<(u8, u32)>,
    /// Table view of a scalar unsigned SRV read through a typed load: user-data index and table
    /// dword ([`UINT_CASCADES`]).
    pub uint_srv: Option<(u8, u32)>,
    /// [`CONSOLE_BOUNDED_LOOPS`]: the iteration limit of the program's loop guards, at least.
    pub loop_limit: Option<u32>,
    /// [`CUBE_ARRAYS`]: the byte offset of the sample that reads a cube array.
    pub cube_array_sample: Option<usize>,
    /// [`SHADOW_ATLAS_LAYOUT`], with `LARP_SHADOW_ATLAS_LAYOUT`: the atlas's stores and reads in the
    /// layout `value << 2 | class`.
    pub shadow_atlas: bool,
}

/// The lowering details of the program in `c`.
pub(super) fn lowering(c: &Container) -> Lowering {
    #[cfg(test)]
    if let Some(l) = TEST_LOWERING.get() {
        return l;
    }
    lowering_of(hash(c))
}

#[cfg(test)]
thread_local! {
    /// What [`lowering`] gives every program on this thread instead ([`set_test_lowering`]).
    static TEST_LOWERING: std::cell::Cell<Option<Lowering>> = const { std::cell::Cell::new(None) };
}

/// Makes [`lowering`] give `l` for every program on this thread (None: by hash again); returns
/// what held before.
#[cfg(test)]
pub(super) fn set_test_lowering(l: Option<Lowering>) -> Option<Lowering> {
    TEST_LOWERING.replace(l)
}

fn lowering_of(h: u64) -> Lowering {
    Lowering {
        alike: ALIKE.contains(&h),
        halves: HALF_WAVE_LDS.contains(&h),
        batch: BATCHED_LANE_READS.contains(&h),
        counted: COUNTED_VIEWS.contains(&h),
        chosen_samplers: CHOSEN_SAMPLERS.contains(&h),
        own_barriers: OWN_BARRIERS.iter().find(|e| e.0 == h).map(|e| e.1),
        ordered_views: ORDERED_VIEWS.contains(&h),
        exchanged_adds: EXCHANGED_ADDS.contains(&h),
        bounded_scalar_reads: BOUNDED_SCALAR_READS.contains(&h),
        rounded_points: ROUNDED_POINT_SAMPLES.contains(&h),
        local_wave_body: LOCAL_WAVE_BODY
            .iter()
            .find(|e| e.0 == h && local_wave_body())
            .map(|e| (e.1, e.2)),
        // The shadow programs access packed tile flags (and the cascades' view) through R32_UINT.
        uint_buffer: (UINT_TILE_LISTS.contains(&h) || UINT_CASCADES.contains(&h)).then_some((4, 480)),
        uint_srv: UINT_CASCADES.contains(&h).then_some((4, 40)),
        loop_limit: CONSOLE_BOUNDED_LOOPS.iter().find(|e| e.0 == h).map(|e| e.1),
        cube_array_sample: CUBE_ARRAYS.iter().find(|e| e.0 == h && cube_arrays_on()).map(|e| e.1),
        shadow_atlas: SHADOW_ATLAS_LAYOUT.contains(&h) && shadow_atlas_layout(),
    }
}

thread_local! {
    /// The lowering details of the program being emitted on this thread ([`enter_lowering`]).
    static LOWERING: std::cell::Cell<Lowering> =
        const { std::cell::Cell::new(Lowering {
            alike: false,
            halves: false,
            batch: false,
            counted: false,
            chosen_samplers: false,
            own_barriers: None,
            ordered_views: false,
            exchanged_adds: false,
            bounded_scalar_reads: false,
            rounded_points: false,
            local_wave_body: None,
            uint_buffer: None,
            uint_srv: None,
            loop_limit: None,
            cube_array_sample: None,
            shadow_atlas: false,
        }) };
}

/// Restores the details that held before [`enter_lowering`] when dropped.
pub(super) struct EnteredLowering(Lowering);

impl Drop for EnteredLowering {
    fn drop(&mut self) {
        LOWERING.set(self.0);
    }
}

/// Makes `l` the current details on this thread until the result is dropped: the lowering
/// reads them ([`current_lowering`]) for every form of the program it tries.
pub(super) fn enter_lowering(l: Lowering) -> EnteredLowering {
    EnteredLowering(LOWERING.replace(l))
}

/// The lowering details of the program being emitted on this thread; none outside
/// [`enter_lowering`].
pub(super) fn current_lowering() -> Lowering {
    LOWERING.get()
}

/// Programs whose stripped forms (`ir::without_early_outs`, `ir::without_skips`, alone or under
/// the wave-wide branches) keep each `s_cbranch_execz` they leave out as a mark, and keep a wave
/// that has no lane left there from what the console does not run behind it (`ir::gone_on`,
/// `lower::Lower::gone`): at an early-out it ends; behind a skip it loads and stores nothing and
/// leaves every loop at its next test. What in the console code asks for it: with the entries.
///
/// Keyed by hash so that no other program reaches the code: CS_ClusterLightsWorldSpace
/// (d3e5b737ea7cc150), whose APPROXIMATE local-waves form also leaves early-outs out, chose
/// another form with it and stays as it was.
pub(super) const STRIPPED_GONE: &[u64] = include!("by_hash/stripped_gone.rs");

/// Whether the program in `c` is one of [`STRIPPED_GONE`].
pub(super) fn stripped_gone(c: &Container) -> bool {
    stripped_gone_of(hash(c))
}

fn stripped_gone_of(h: u64) -> bool {
    STRIPPED_GONE.contains(&h)
}

/// The hash `c` is known by, as a number (its 16 hex digits).
pub(super) fn hash(c: &Container) -> u64 {
    let h = blake3::hash(c.raw);
    u64::from_be_bytes(h.as_bytes()[..8].try_into().expect("8 bytes"))
}

/// The rule for the program in `c`, if it has one.
pub(super) fn rule(c: &Container) -> Option<Rule> {
    rule_of(hash(c))
}

fn rule_of(h: u64) -> Option<Rule> {
    let whole = WHOLE.iter().find(|e| e.0 == h).map(|e| e.1);
    whole.or_else(|| sites_off_rule_of(h, super::sites_lmb_on())).or_else(|| {
        (super::lmb_opt() & super::bitcode::opt::LMB_WHOLE != 0 && super::lower::host_max_wave_is_32())
            .then(|| lmb_rule_of(h))
            .flatten()
    })
}

/// [`WHOLE`] entries for programs whose walks larp-more-better's sites table substitutes as host
/// ray queries (`LARP_SHADER_SITES=lmb`, [`super::sites_lmb_on`]): read only without it, so the
/// substituted programs keep the forms that table was made with. The wave64 trace pass of the
/// ray-traced shadow mask CS_TraceShadowRays_Fullres (4e816e1ef600ddcf) as the console runs it on
/// a host of 32-lane waves, two console lanes per host thread: every other exact form refused it
/// there and it ran in the approximate form, each half-wave its own wave-wide values (half-tile
/// RT shadow results). From Vertex v3.2.4 (git.gtahub.st/proneon/Vertex, GPL-3.0-or-later)
/// `by_hash/whole.rs`, there from LarpSandwich 77023eca. (Vertex's sibling CS_TraceShadowRays_Full
/// 07c93bfb77fecebb is left out: here it is refused for 32 lanes before any rule is read, a
/// descriptor read only as data at 0x2070, and runs as its replacement.) Through [`rule_of`], so
/// in the program's rules digest (tag 3) only where it applies.
const WHOLE_SITES_OFF: &[(u64, Rule)] = &[
    (0x4e81_6e1e_f600_ddcf, Rule::LanePairs), // CS_TraceShadowRays_Fullres
];

fn sites_off_rule_of(h: u64, sites_lmb: bool) -> Option<Rule> {
    if sites_lmb {
        return None;
    }
    WHOLE_SITES_OFF.iter().find(|e| e.0 == h).map(|e| e.1)
}

/// larp-more-better's [`WHOLE`] entries for programs ours does not name
/// (`LARP_SHADER_LMB_OPT=whole`, [`super::lmb_opt`]): forms that keep the console's results for
/// console wave64 compute programs on a host whose own widest waves are 32 lanes (NVIDIA). An
/// AMD host, its wave32 retries included, never reads them. Through [`rule_of`], so in the
/// program's rules digest (tag 3) only where it applies.
const WHOLE_LMB: &[(u64, Rule)] = include!("by_hash/whole_lmb.rs");

fn lmb_rule_of(h: u64) -> Option<Rule> {
    WHOLE_LMB.iter().find(|e| e.0 == h).map(|e| e.1)
}

/// Wave64 compute programs that try lane pairs (`super::lane_pairs`) before their own
/// [`WHOLE`] rule on a host whose own widest waves are 32 lanes (NVIDIA): their loops at
/// the named offsets otherwise spin to the translator's iteration limit there. Ported from
/// motherforge/mothercore a53273c91b (v0.2.6, GPL-3.0-or-later), which gives them
/// `Rule::LanePairs` outright; here the [`WHOLE`] rule stays and runs where lane pairs are
/// refused, and a 64-lane host (AMD, its wave32 retries included) is left as it was.
const PAIRS_FIRST_ON_WAVE32: [u64; 3] = [
    // CS_ProjDecalResolve_Scalarized (`Rule::ConsoleBranches`): waterfall loops at 0x9e0 and
    // 0x1598.
    0xe4a9_f58e_3acf_cf7b,
    // CS_ProjDecalReduceClassification_Scalarized (in `stripped_gone.rs`): the loop at 0x1198
    // on inactive lanes.
    0x1f1f_bd86_7597_3da2,
    // CS_GatherDensityAreaForReadBack (`Rule::WaveWideMade`): the loop at 0x3978.
    0x2561_af95_77c4_7289,
];

/// `LARP_WAVE32_PAIRS_FIRST` (on unless `0`/`off`): [`PAIRS_FIRST_ON_WAVE32`]. Only a host whose
/// own widest waves are 32 lanes is affected. Part of the program's rules digest (tag 18).
fn wave32_pairs_first_on() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| {
        !std::env::var("LARP_WAVE32_PAIRS_FIRST")
            .is_ok_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "0" | "off" | "false"))
    })
}

/// Whether the program of hash `h` tries lane pairs first on a host whose own widest waves are
/// `host_wave32` ([`PAIRS_FIRST_ON_WAVE32`]).
fn pairs_first_of(h: u64, host_wave32: bool) -> bool {
    host_wave32 && PAIRS_FIRST_ON_WAVE32.contains(&h) && wave32_pairs_first_on()
}

/// [`pairs_first_of`] for the program in `c` on this host (its own widest waves, not a 64-lane
/// host's wave32 retry).
pub(super) fn pairs_first(c: &Container) -> bool {
    pairs_first_of(hash(c), super::lower::host_max_wave_is_32())
}

/// [`rules_for`] of a program no table names.
pub const NO_RULES: [u8; 32] = [0; 32];

fn scoped_digest(cell: &'static std::sync::OnceLock<[u8; 32]>, text: &'static str) -> &'static [u8; 32] {
    cell.get_or_init(|| *blake3::hash(text.as_bytes()).as_bytes())
}

fn scoped_rayquery_digest() -> &'static [u8; 32] {
    static DIGEST: std::sync::OnceLock<[u8; 32]> = std::sync::OnceLock::new();
    scoped_digest(&DIGEST, crate::SCOPED_RAYQUERY)
}

fn scoped_alike_digest() -> &'static [u8; 32] {
    static DIGEST: std::sync::OnceLock<[u8; 32]> = std::sync::OnceLock::new();
    scoped_digest(&DIGEST, crate::SCOPED_ALIKE)
}

fn scoped_own_bits_digest() -> &'static [u8; 32] {
    static DIGEST: std::sync::OnceLock<[u8; 32]> = std::sync::OnceLock::new();
    scoped_digest(&DIGEST, crate::SCOPED_OWN_BITS)
}

fn scoped_sites_plan_digest() -> &'static [u8; 32] {
    static DIGEST: std::sync::OnceLock<[u8; 32]> = std::sync::OnceLock::new();
    scoped_digest(&DIGEST, crate::SCOPED_SITES_PLAN)
}

/// The digest of the site machinery of larp-more-better ([`super::sites_lmb`] and its lowering):
/// one digest of both files, which a program substituted there takes with
/// [`scoped_rayquery_digest`] (its validity test and trace are `emit/rayquery.rs`'s).
fn scoped_sites_lmb_digest() -> &'static [u8; 32] {
    static DIGEST: std::sync::OnceLock<[u8; 32]> = std::sync::OnceLock::new();
    DIGEST.get_or_init(|| {
        let mut h = blake3::Hasher::new();
        for text in [crate::SCOPED_SITES_LMB, crate::SCOPED_RAYQUERY_LMB] {
            h.update(&(text.len() as u64).to_le_bytes());
            h.update(text.as_bytes());
        }
        *h.finalize().as_bytes()
    })
}

fn scoped_pairs_digest() -> &'static [u8; 32] {
    static DIGEST: std::sync::OnceLock<[u8; 32]> = std::sync::OnceLock::new();
    scoped_digest(&DIGEST, crate::SCOPED_PAIRS)
}

fn scoped_intersect_digest() -> &'static [u8; 32] {
    static DIGEST: std::sync::OnceLock<[u8; 32]> = std::sync::OnceLock::new();
    scoped_digest(&DIGEST, crate::SCOPED_INTERSECT)
}

fn scoped_perm_digest() -> &'static [u8; 32] {
    static DIGEST: std::sync::OnceLock<[u8; 32]> = std::sync::OnceLock::new();
    scoped_digest(&DIGEST, crate::SCOPED_PERM)
}

fn scoped_counted_digest() -> &'static [u8; 32] {
    static DIGEST: std::sync::OnceLock<[u8; 32]> = std::sync::OnceLock::new();
    scoped_digest(&DIGEST, crate::SCOPED_COUNTED)
}

pub(super) fn tag13_gate(program: &crate::native::NativeProgram, host_wave32: bool) -> bool {
    host_wave32
        && program.wave64
        && matches!(
            program.io,
            crate::native::StageIo::Cs(cs) if cs.threads.iter().product::<u32>() > 32
        )
}

/// The rules by hash and optional subsystem sources that apply to `container`,
/// as one digest (tags 1–7 for rules/tables, and tags 11–17 for scoped
/// subsystems: `rayquery.rs` + `sites/plan.rs` for `sites`, `alike.rs` for
/// `ALIKE`, `own_bits.rs` for wave64 CS > 32 threads on wave32 hosts,
/// `bitcode/pairs.rs` for `Rule::LanePairs` on wave64 CS targeting wave32 and
/// for a one-wave wave64 CS with a loop there,
/// `intersect.rs` for BVH ops, `lower/perm.rs` for `v_perm_b32`/`v_movrel*`,
/// and `counted.rs` for backward branches); [`NO_RULES`] when none applies.
pub fn rules_for(container: &[u8]) -> [u8; 32] {
    let Ok(c) = Container::parse(container) else {
        return NO_RULES;
    };
    let h = hash(&c);
    let program = super::translated_program(&c).ok();
    let r = rules(&c);
    let may_retry_wave32 = super::lower::host_runs_wave64() && !super::host_uses_wave32();
    host_rules_digest(h, program.as_ref(), r, may_retry_wave32)
}

/// [`rules_digest`] on this host. `may_retry_wave32`: the host's widest waves are 64 lanes
/// and it runs waves of 32 too (AMD RDNA), so `translate` may translate a program once more
/// with the forms for 32 lanes (`lower::with_forced_wave32`). The rules and scoped sources
/// that retry runs through (the 32-lane CODE rules, `own_bits.rs`, `bitcode/pairs.rs`) are
/// then in the digest as well, or an edit to them alone would serve the retried programs a
/// translation made before it. The digest is the host's own wherever the two agree.
fn host_rules_digest(
    h: u64,
    program: Option<&crate::native::NativeProgram>,
    r: Rules,
    may_retry_wave32: bool,
) -> [u8; 32] {
    let digest = |host_wave32: bool| {
        rules_digest(
            h,
            program,
            r,
            host_wave32,
            #[cfg(test)]
            None,
        )
    };
    let own = digest(super::host_uses_wave32());
    if !may_retry_wave32 {
        return own;
    }
    let forced = super::lower::with_forced_wave32(|| digest(true));
    if forced == own {
        return own;
    }
    let mut both = blake3::Hasher::new();
    both.update(&own);
    both.update(&forced);
    *both.finalize().as_bytes()
}

fn rules_digest(
    h: u64,
    program: Option<&crate::native::NativeProgram>,
    r: Rules,
    host_wave32: bool,
    #[cfg(test)] tags: Option<&mut Vec<u64>>,
) -> [u8; 32] {
    rules_digest_with_scoped(
        h,
        program,
        r,
        host_wave32,
        scoped_rayquery_digest(),
        scoped_sites_plan_digest(),
        scoped_alike_digest(),
        scoped_own_bits_digest(),
        scoped_pairs_digest(),
        scoped_intersect_digest(),
        scoped_perm_digest(),
        scoped_counted_digest(),
        #[cfg(test)]
        tags,
    )
}

#[allow(clippy::too_many_arguments)]
fn rules_digest_with_scoped(
    h: u64,
    program: Option<&crate::native::NativeProgram>,
    r: Rules,
    host_wave32: bool,
    scoped_rayquery: &[u8; 32],
    scoped_sites_plan: &[u8; 32],
    scoped_alike: &[u8; 32],
    scoped_own_bits: &[u8; 32],
    scoped_pairs: &[u8; 32],
    scoped_intersect: &[u8; 32],
    scoped_perm: &[u8; 32],
    scoped_counted: &[u8; 32],
    #[cfg(test)] mut tags: Option<&mut Vec<u64>>,
) -> [u8; 32] {
    let mut f = Feed(blake3::Hasher::new());
    let mut any = false;
    macro_rules! push_tag {
        ($tag:expr) => {{
            f.u64($tag);
            #[cfg(test)]
            if let Some(log) = tags.as_deref_mut() {
                log.push($tag);
            }
        }};
    }
    // [`CODE`], by the code of the program `translate` builds from
    // (`NativeProgram::patched_code`), on this host
    for rule in program.into_iter().flat_map(|p| code_rules(&p.code)) {
        let Code { len, fnv, from, to, words, every_host } = rule;
        push_tag!(1);
        f.usize(*len);
        f.u64(*fnv);
        f.usize(*from);
        f.usize(*to);
        f.list(words, |f, &w| f.u32(w));
        f.bool(*every_host);
        any = true;
    }
    // [`LDS_BYTES`], by the same code (only for the programs it names, so every other key stays
    // as it was)
    if let Some(bytes) = program.and_then(|p| lds_rule(p.code.len(), code_key(&p.code))) {
        push_tag!(20);
        f.u32(bytes);
        any = true;
    }
    // `LARP_GI_DISOCCLUSION_FIX` ([`super::gi_fill`]): the code it adds, only when on and for
    // its one program, so that every other key (and this one, off) stays as it was
    if let Some(words) = program.and_then(|p| super::gi_fill::key_words(&p.code)) {
        push_tag!(19);
        f.list(words, |f, &w| f.u32(w));
        any = true;
    }
    // [`TABLE`], by the code's key
    if r != Rules::default() {
        let Rules { swizzle_exec, unread } = r;
        push_tag!(2);
        f.bool(swizzle_exec);
        f.list(unread, |f, u| {
            let Unread { join, from, regs } = u;
            f.usize(*join);
            f.usize(*from);
            f.list(regs, |f, &r| f.reg(r));
        });
        any = true;
    }
    // [`WHOLE`]
    if let Some(rule) = rule_of(h) {
        push_tag!(3);
        f.u64(match rule {
            Rule::WaveWide => 0,
            Rule::LanePairs => 1,
            Rule::ConsoleBranches => 2,
            Rule::WaveWideMade => 3,
            Rule::LocalWaves => 4,
        });
        any = true;
    }
    // the lowering lists
    let l = lowering_of(h);
    if l != Lowering::default() {
        let Lowering {
            alike, halves, batch, counted, chosen_samplers, own_barriers, ordered_views, exchanged_adds,
            bounded_scalar_reads, rounded_points, local_wave_body, uint_buffer, uint_srv, loop_limit,
            cube_array_sample, shadow_atlas,
        } = l;
        push_tag!(4);
        for on in [alike, halves, batch, counted, chosen_samplers] {
            f.bool(on);
        }
        match own_barriers {
            None => f.u64(0),
            Some(dwords) => {
                f.u64(1);
                f.u32(dwords);
            }
        }
        f.bool(ordered_views);
        f.bool(exchanged_adds);
        if let Some((user_data, dword)) = uint_buffer {
            f.u64(8);
            f.u64(u64::from(user_data));
            f.u32(dword);
        }
        // Only when on, so that the digest of every program the list does not name stays
        // as it was.
        if bounded_scalar_reads {
            f.u64(9);
        }
        // (fed only when on, so the keys of the programs listed before it stay as they were)
        if rounded_points {
            f.u64(10);
        }
        // (fed only when on, so the keys of the programs listed before it stay as they were)
        if let Some((from, to)) = local_wave_body {
            f.u64(11);
            f.usize(from);
            f.usize(to);
        }
        // (fed only when on, so the keys of the programs listed before it stay as they were)
        if let Some(limit) = loop_limit {
            f.u64(12);
            f.u32(limit);
        }
        // (fed only when on, so the keys of the programs listed before it stay as they were)
        if let Some((user_data, dword)) = uint_srv {
            f.u64(13);
            f.u64(u64::from(user_data));
            f.u32(dword);
        }
        // (fed only when on, so the keys of the programs listed before it stay as they were)
        if let Some(offset) = cube_array_sample {
            f.u64(14);
            f.usize(offset);
        }
        // (fed only when on, so the keys of the programs listed before it stay as they were)
        if shadow_atlas {
            f.u64(15);
        }
        any = true;
    }
    if idle_lds_reads_of(h) {
        push_tag!(5);
        any = true;
    }
    // `LARP_WATER_UNWRITTEN`: only when on and for its one program, so every other key (and this
    // one, off) stays as it was
    if water_unwritten() && h == WATER_RESOLVE_HASH {
        push_tag!(31);
        feed_water_fallback(&mut f);
        any = true;
    }
    if stripped_gone_of(h) {
        push_tag!(6);
        any = true;
    }
    // (tag 7 + tag 11 for scoped `emit/rayquery.rs` and `emit/sites/plan.rs`)
    // (with `LARP_SHADER_SITES=lmb` the table and machinery of [`super::sites_lmb`] in its
    // place, fed after a mark of their own; without it nothing of them is fed)
    let lmb = super::sites_lmb_on();
    let has_site = if lmb { super::sites_lmb::feed(h, &mut f) } else { super::sites::feed(h, &mut f) };
    if has_site {
        #[cfg(test)]
        if let Some(log) = tags.as_deref_mut() {
            log.push(7);
        }
        push_tag!(11);
        f.bytes(scoped_rayquery);
        if lmb {
            f.u64(0x4c4d_4253_4954_4553);
            f.bytes(scoped_sites_lmb_digest());
        } else {
            f.bytes(scoped_sites_plan);
        }
        any = true;
    }
    if l.alike {
        push_tag!(12);
        f.bytes(scoped_alike);
        any = true;
    }
    if program.is_some_and(|p| tag13_gate(p, host_wave32)) {
        push_tag!(13);
        f.bytes(scoped_own_bits);
        any = true;
    }
    let features = program.map_or(crate::gfx10::CodeFeatures::ALL, |p| {
        crate::gfx10::scan_features(&p.patched_code())
    });
    // (`emit_forms` may also take lane pairs for a group of one console wave with a loop, once
    // it has lowered the program: [`super::one_console_wave`]; not with `LARP_ONE_WAVE_PAIRS=0`)
    let one_wave_loop = super::one_wave_pairs()
        && program.is_some_and(super::one_console_wave)
        && features.backward_branch;
    // (lane pairs tried first on a 32-lane host, [`PAIRS_FIRST_ON_WAVE32`]; fed only then, so
    // every other program's key and every 64-lane host's stay as they were)
    let pairs_first = pairs_first_of(h, host_wave32 && super::lower::host_max_wave_is_32());
    if pairs_first {
        push_tag!(18);
        any = true;
    }
    if host_wave32
        && ((rule_of(h) == Some(Rule::LanePairs) || pairs_first)
            && program.is_none_or(|p| p.stage == crate::native::HwStage::Cs && p.wave64)
            || one_wave_loop)
    {
        push_tag!(14);
        f.bytes(scoped_pairs);
        any = true;
    }
    if features.bvh {
        push_tag!(15);
        f.bytes(scoped_intersect);
        any = true;
    }
    if features.perm_or_indexed_vgpr {
        push_tag!(16);
        f.bytes(scoped_perm);
        any = true;
    }
    if features.backward_branch || has_site {
        push_tag!(17);
        f.bytes(scoped_counted);
        any = true;
    }
    // `LARP_ROAD_NORMAL_GRADIENTS` ([`super::bitcode::opt::road_on`]): only when on and for its one program, so that every other key (and
    // this one, off) stays as it was
    if h == super::bitcode::opt::ROAD_MATERIAL && super::bitcode::opt::road_on() {
        push_tag!(20);
        any = true;
    }
    if any { *f.0.finalize().as_bytes() } else { NO_RULES }
}

/// The encoding [`rules_for`] digests: every number as 8 bytes little-endian, a list with its
/// length first, a choice by a number of its own.
pub(super) struct Feed(blake3::Hasher);

impl Feed {
    pub(super) fn u64(&mut self, v: u64) {
        self.0.update(&v.to_le_bytes());
    }

    pub(super) fn usize(&mut self, v: usize) {
        self.u64(v as u64);
    }

    pub(super) fn u32(&mut self, v: u32) {
        self.u64(u64::from(v));
    }

    pub(super) fn u8(&mut self, v: u8) {
        self.u64(u64::from(v));
    }

    pub(super) fn bool(&mut self, v: bool) {
        self.u64(u64::from(v));
    }

    pub(super) fn reg(&mut self, r: Reg) {
        match r {
            Reg::S(n) => {
                self.u64(0);
                self.u8(n);
            }
            Reg::Scc => self.u64(1),
            Reg::V(n) => {
                self.u64(2);
                self.u8(n);
            }
        }
    }

    pub(super) fn list<T>(&mut self, items: &[T], mut each: impl FnMut(&mut Self, &T)) {
        self.usize(items.len());
        for item in items {
            each(self, item);
        }
    }

    pub(super) fn bytes(&mut self, v: &[u8]) {
        self.usize(v.len());
        self.0.update(v);
    }
}

#[cfg(test)]
mod sun_tile_tests {
    use super::SUN_TILE_PACK;

    #[test]
    fn packed_tile_writes_are_single_word_scalar_edits() {
        // CS_DepthProcessingHBO (2f03a2df10503cef), then CS_DepthProcessing (6298cb5bfeb38e94).
        let programs = [
            (7424usize, 0x7c6d_ae8c_1b0c_607bu64, [0x1330usize, 0x1354]),
            (5376, 0xef59_5edc_73bc_edba, [0x0c6c, 0x0ca4]),
        ];
        assert_eq!(SUN_TILE_PACK.len(), 2 * programs.len());
        for (pair, (len, fnv, offsets)) in SUN_TILE_PACK.chunks_exact(2).zip(programs) {
            let mut bytes = Vec::new();
            for (patch, offset) in pair.iter().zip(offsets) {
                assert_eq!((patch.len, patch.fnv), (len, fnv));
                assert_eq!((patch.from, patch.to, patch.words.len()), (offset, offset + 4, 1));
                assert!(patch.every_host);
                bytes.extend(patch.words[0].to_le_bytes());
            }
            bytes.extend(0xbf81_0000u32.to_le_bytes());
            let ins = crate::gfx10::decode(&bytes).unwrap();
            assert_eq!(ins[0].name(), Some("s_and_b32"));
            assert_eq!(ins[1].name(), Some("s_lshl4_add_u32"));
            assert_eq!(ins[2].name(), Some("s_endpgm"));
        }
    }

    /// The title's words the CS_DepthProcessing edits replace, and theirs, as the decoder
    /// reads them (the title's from shaders.rpf, 6298cb5bfeb38e94 at 0xc6c and 0xca4).
    #[test]
    fn depth_processing_edits_replace_the_shift_and_the_or() {
        let text = |word: u32| {
            let mut bytes = word.to_le_bytes().to_vec();
            bytes.extend(0xbf81_0000u32.to_le_bytes());
            crate::gfx10::decode(&bytes).unwrap()[0].text(true)
        };
        assert_eq!(text(0x8F0B_8410), "s_lshl_b32 s11, s16, 4");
        assert_eq!(text(0x882C_0B0A), "s_or_b32 s44, s10, s11");
        assert_eq!(text(SUN_TILE_PACK[2].words[0]), "s_and_b32 s11, s16, 15");
        assert_eq!(text(SUN_TILE_PACK[3].words[0]), "s_lshl4_add_u32 s44, s11, s10");
    }

    /// The packed byte is the low byte of the console's `low | high << 4`, and bit 1 (skip
    /// the shadow classification) comes from the low field only.
    #[test]
    fn packed_byte_is_the_low_byte_and_keeps_bit_1_of_the_low_field() {
        let [mask_hbo, pack_hbo, mask, pack] = SUN_TILE_PACK else { panic!("expected four edits") };
        let regs = |w: u32| ((w >> 16) & 127, w & 255, (w >> 8) & 255);
        for (mask, pack, want_mask, want_pack) in
            [(mask_hbo, pack_hbo, (9, 20, 128 + 15), (46, 9, 8)), (mask, pack, (11, 16, 128 + 15), (44, 11, 10))]
        {
            let (dst, src, literal) = regs(mask.words[0]);
            let (out, high, low) = regs(pack.words[0]);
            assert_eq!((dst, src, literal), want_mask);
            assert_eq!((out, high, low), want_pack);
            assert_eq!(high, dst, "the pack reads the masked field");
            for any in 0..=255u32 {
                for all in 0..=15 {
                    let packed = ((any & (literal - 128)) << 4) + all;
                    assert_eq!(packed, ((any << 4) | all) & 255);
                    assert_eq!(packed & 2, all & 2);
                }
            }
        }
    }
}

#[cfg(test)]
mod water_unwritten_tests {
    use super::*;
    use crate::native::{ResourceType, RootType, UsedResource};

    #[test]
    fn only_the_two_five_tap_searches_are_checked() {
        for base in [0x12244, 0x1246c] {
            for delta in [0, 0x50, 0x8c, 0xd0, 0x128] {
                assert!(is_water_fallback_load(0x9a33_a94e_2820_9a2f, base + delta));
                assert!(!is_water_fallback_load(WATER_RESOLVE_HASH ^ 1, base + delta));
            }
        }
        // A depth-guided tap and the history input are the title's.
        assert!(!is_water_fallback_load(WATER_RESOLVE_HASH, 0x112bc));
        assert!(!is_water_fallback_load(WATER_RESOLVE_HASH, 0x127b8));
        // Off (unset in tests): nothing.
        assert!(!water_fallback_load(WATER_RESOLVE_HASH, 0x12244));
        assert!(!water_ray_load(WATER_RESOLVE_HASH, Some(WATER_RAY_ID)));
    }

    #[test]
    fn the_full_resolution_words_leave_the_fallback_loads_where_they_are() {
        // `LARP_WATER_FULL_RES`'s words replace `from..to` in place (padded with `s_nop`, the
        // code's length kept), and none of an instruction the check looks for (each load 8 bytes).
        for rule in WATER_RESOLVE {
            assert!(4 * rule.words.len() <= rule.to - rule.from, "in place");
            for &load in WATER_FALLBACK_LOADS {
                assert!(load + 8 <= rule.from || load >= rule.to, "{load:#x} in {:#x}..{:#x}", rule.from, rule.to);
            }
        }
    }

    #[test]
    fn the_ray_id_needs_its_view_in_the_lights_table() {
        let id = UsedResource {
            kind: ResourceType::Srv,
            root: RootType::Table,
            table_offset_dwords: 48,
            lower_bound: 6,
            stride: 0,
            dwords: 8,
            user_data: 3,
            slot: 1,
        };
        assert_eq!(water_ray_view(Some(WATER_RADIANCE), 3, &[id]), Some(WATER_RAY_ID));
        assert_eq!(water_ray_view(Some(WATER_RAY_ID), 3, &[id]), None, "the light's own place");
        assert_eq!(water_ray_view(None, 3, &[id]), None);
        assert_eq!(water_ray_view(Some(WATER_RADIANCE), 4, &[id]), None, "another table");
        for other in [
            UsedResource { kind: ResourceType::Uav, ..id },
            UsedResource { root: RootType::Constants, ..id },
            UsedResource { table_offset_dwords: 56, ..id },
            UsedResource { dwords: 4, ..id },
        ] {
            assert_eq!(water_ray_view(Some(WATER_RADIANCE), 3, &[other]), None);
        }
    }
}

#[cfg(test)]
mod haze_tests {
    use super::{CODE, HAZE_TIGHT_HISTORY, SUN_TILE_PACK};

    /// CS_ReconstructRaymarchClassifiedNoAlpha, ...Full: the length and key of the code, and the
    /// `v_cndmask_b32` that chooses the history's share.
    const PROGRAMS: [(usize, u64, usize); 2] =
        [(16640, 0xf0be_87b0_bd37_d69e, 0x26ec), (18368, 0xdff4_546b_752d_2394, 0x2b40)];

    const INLINE_0: u32 = 128;
    const INLINE_HALF: u32 = 240;
    const INLINE_1: u32 = 242;
    const V_ADD_F32: u32 = 3;
    const V_FMAC_F32: u32 = 0x2b;

    /// vodka #4018's test: each rule replaces one word and changes only the operand it is meant
    /// to; six deviations bounded on both sides and one share halved in each program.
    #[test]
    fn haze_rules_bound_six_channels_by_one_deviation_and_halve_the_share_of_old_texels() {
        for (len, fnv, share) in PROGRAMS {
            let rules: Vec<_> = HAZE_TIGHT_HISTORY.iter().filter(|r| r.len == len && r.fnv == fnv).collect();
            let (mut below, mut above, mut halved) = (Vec::new(), Vec::new(), 0);
            let mut places = Vec::new();
            for rule in rules {
                assert!(rule.every_host);
                assert_eq!((rule.from % 4, rule.to, rule.words.len()), (0, rule.from + 4, 1));
                assert!(rule.to <= len && !places.contains(&rule.from));
                places.push(rule.from);
                let word = rule.words[0];
                let (source, deviation) = (word & 0x1ff, (word >> 9) & 0xff);
                match word >> 25 {
                    _ if rule.from == share + 4 => {
                        assert_eq!(source, INLINE_HALF);
                        halved += 1;
                    }
                    V_ADD_F32 => {
                        assert_eq!(source, INLINE_0, "mean - (0 + deviation)");
                        below.push(deviation);
                    }
                    V_FMAC_F32 => {
                        assert_eq!(source, INLINE_1, "mean + 1.0 * deviation");
                        above.push(deviation);
                    }
                    other => panic!("{:#x}: operation {other:#x}", rule.from),
                }
            }
            below.sort_unstable();
            above.sort_unstable();
            assert_eq!((below.len(), halved), (6, 1));
            assert_eq!(below, above, "the same six deviations on both sides");
        }
        assert_eq!(HAZE_TIGHT_HISTORY.len(), 26);
    }

    /// The one-instruction words decode as the operations named; no other rule of the table
    /// touches these two programs (the switch adds the only change).
    #[test]
    fn haze_words_decode_and_no_other_rule_has_these_programs() {
        for (len, fnv, share) in PROGRAMS {
            for rule in HAZE_TIGHT_HISTORY.iter().filter(|r| r.len == len && r.fnv == fnv && r.from != share + 4) {
                let mut bytes = rule.words[0].to_le_bytes().to_vec();
                bytes.extend(0xbf81_0000u32.to_le_bytes());
                let ins = crate::gfx10::decode(&bytes).unwrap();
                assert!(matches!(ins[0].name(), Some("v_add_f32" | "v_fmac_f32")), "{:#x}", rule.from);
            }
            assert!(!CODE.iter().chain(SUN_TILE_PACK).any(|r| r.len == len && r.fnv == fnv));
        }
    }
}

#[cfg(test)]
mod rt_shadow_denoise_tests {
    use super::{CODE, DENOISE_TAIL, HAZE_TIGHT_HISTORY, RT_SHADOW_DENOISE, SUN_TILE_PACK};

    /// Where `s_branch` at `at` lands.
    fn branch_target(at: usize, word: u32) -> usize {
        assert_eq!(word >> 16, 0xBF82, "s_branch");
        (at as i64 + 4 + 4 * i64::from(word as u16 as i16)) as usize
    }

    /// Each program: a one-word jump at the sum's last add to the tail, the tail's add, the
    /// multiply by 1/9 and the jump back behind the add; the words decode as named.
    #[test]
    fn the_jump_lands_on_the_tail_and_the_tail_returns_behind_the_add() {
        assert_eq!(RT_SHADOW_DENOISE.len(), 4);
        for pair in RT_SHADOW_DENOISE.chunks(2) {
            let (jump, tail) = (&pair[0], &pair[1]);
            assert_eq!((jump.len, jump.fnv), (tail.len, tail.fnv));
            assert!(jump.every_host && tail.every_host);
            assert_eq!((jump.to - jump.from, jump.words.len()), (4, 1));
            assert_eq!((tail.to - tail.from, tail.words.len()), (16, 4));
            assert!(tail.to <= tail.len && jump.to <= tail.from);
            assert_eq!(branch_target(jump.from, jump.words[0]), tail.from);
            assert_eq!(branch_target(tail.from + 12, tail.words[3]), jump.to);
            let mut bytes: Vec<u8> = tail.words[..3].iter().flat_map(|w| w.to_le_bytes()).collect();
            bytes.extend(0xBF81_0000u32.to_le_bytes());
            let ins = crate::gfx10::decode(&bytes).unwrap();
            assert_eq!(ins[0].text(true), "v_add_f32 v5, v11, v0");
            assert_eq!(ins[1].name(), Some("v_mul_f32"));
            assert_eq!(ins[1].words, [0x100A_0AFF, 0x3DE3_8E39]);
            assert_eq!(ins[2].name(), Some("s_endpgm"));
        }
        assert_eq!(f32::from_bits(DENOISE_TAIL[2]), 1.0 / 9.0);
    }

    /// `v_mul_f32 v5, lit, v5`: VOP2 opcode 8, source 0 the literal (255), both v5.
    #[test]
    fn the_multiply_is_v5_times_the_literal() {
        let vop2 = |op: u32, dst: u32, src0: u32, src1: u32| op << 25 | dst << 17 | src1 << 9 | src0;
        assert_eq!(DENOISE_TAIL[0], vop2(3, 5, 256 + 11, 0), "v_add_f32 v5, v11, v0");
        assert_eq!(DENOISE_TAIL[1], vop2(8, 5, 255, 5));
    }

    /// No other rule of the tables touches these two programs.
    #[test]
    fn no_other_rule_has_these_programs() {
        for r in RT_SHADOW_DENOISE {
            assert!(!CODE.iter().chain(SUN_TILE_PACK).chain(HAZE_TIGHT_HISTORY).any(|o| o.len == r.len && o.fnv == r.fnv));
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn lmb_whole_names_only_programs_whole_does_not() {
        for (h, _) in super::WHOLE_LMB {
            assert!(super::WHOLE.iter().all(|e| e.0 != *h), "{h:016x} in both tables");
        }
        // off on every host unless asked
        assert!(super::WHOLE_LMB.iter().all(|e| super::rule_of(e.0).is_none()) || super::super::lmb_opt() != 0);
    }

    /// VIcious Cycle's folded programs that lane pairs take here.
    #[test]
    fn folded_programs_as_lane_pairs() {
        let folded = [
            0xbfad_8c67_43ac_5977,
            0xbad0_1f53_f532_48e5,
            0x58ea_f4a1_7110_2e0a,
            0xb1eb_5db3_61c1_0621,
            0xc078_2359_1d4c_66c0,
            0x8dd8_d739_047f_e557,
        ];
        for h in folded {
            let rule = super::WHOLE.iter().find(|e| e.0 == h).map(|e| e.1);
            assert_eq!(rule, Some(super::Rule::LanePairs), "{h:016x}");
        }
    }

    /// SHADDER v11.0 CULLED_AS_481: the batch culls whose lane pairs flicker on NVIDIA are not in
    /// larp-more-better's table, nor in any other that would give them a rule.
    #[test]
    fn culled_as_481_have_no_rule() {
        for h in [0x5567_9a05_4764_9d0b, 0x89d0_8e56_1897_d4e5, 0x369c_be90_6ea7_2764] {
            assert!(super::WHOLE_LMB.iter().chain(super::WHOLE).all(|e| e.0 != h), "{h:016x}");
            assert_eq!(super::lmb_rule_of(h), None);
        }
    }

    /// The trace pass's lane pairs are read only without larp-more-better's sites table, and
    /// no other table names them.
    #[test]
    fn sites_off_rules_only_without_lmb_sites() {
        for &(h, rule) in super::WHOLE_SITES_OFF {
            assert_eq!(rule, super::Rule::LanePairs);
            assert_eq!(super::sites_off_rule_of(h, false), Some(rule));
            assert_eq!(super::sites_off_rule_of(h, true), None);
            assert!(super::WHOLE.iter().chain(super::WHOLE_LMB).all(|e| e.0 != h), "{h:016x}");
        }
        assert_eq!(super::sites_off_rule_of(0x0a5e_cfee_6b79_e13b, false), None);
    }

    /// The two water transmission volumetrics programs are taken as the console runs them on a
    /// host of 32-lane waves (larp-more-better v0.8.0's waterline fix), and keep their code rules.
    #[test]
    fn transmission_volumetrics_are_wave_wide() {
        for h in [0x6871_d6e4_b3ac_9a10, 0xa101_79ab_7eda_0dc3] {
            let rule = super::WHOLE.iter().find(|e| e.0 == h).map(|e| e.1);
            assert_eq!(rule, Some(super::Rule::WaveWide), "{h:016x}");
        }
        assert!(super::CODE.iter().any(|r| (r.len, r.fnv) == (44800, 0x19f9_5310_bb6c_3a94)));
        assert!(super::CODE.iter().any(|r| (r.len, r.fnv) == (44032, 0x3167_8bb5_96b1_579e)));
    }

    /// Two of Vertex's tile programs are [`super::WHOLE`]'s now, with its rules.
    #[test]
    fn tile_programs_of_the_lit_picture_and_local_shadows() {
        let rule = |h: u64| super::WHOLE.iter().find(|e| e.0 == h).map(|e| e.1);
        assert_eq!(rule(0xeb9a_057a_81d1_8c42), Some(super::Rule::WaveWide));
        assert_eq!(rule(0x2620_6188_6907_2a85), Some(super::Rule::LanePairs));
    }

    use super::*;

    /// Each program once per table: of a hash [`TABLE`], [`WHOLE`] or [`OWN_BARRIERS`] names
    /// twice only the first entry would be read, and a list that names one twice holds a copy
    /// meant for another program. ([`CODE`] may hold several stretches of one program's code.)
    /// The tables are grouped by program family, not sorted; lookups and [`rules_for`] do not
    /// depend on the order.
    #[test]
    fn tables_name_each_program_once() {
        let tables: [(&str, Vec<u64>); 15] = [
            ("CUBE_ARRAYS", CUBE_ARRAYS.iter().map(|e| e.0).collect()),
            ("TABLE", TABLE.iter().map(|e| e.0).collect()),
            ("WHOLE", WHOLE.iter().map(|e| e.0).collect()),
            ("OWN_BARRIERS", OWN_BARRIERS.iter().map(|e| e.0).collect()),
            ("IDLE_LDS_READS", IDLE_LDS_READS.to_vec()),
            ("ALIKE", ALIKE.to_vec()),
            ("HALF_WAVE_LDS", HALF_WAVE_LDS.to_vec()),
            ("BATCHED_LANE_READS", BATCHED_LANE_READS.to_vec()),
            ("COUNTED_VIEWS", COUNTED_VIEWS.to_vec()),
            ("CHOSEN_SAMPLERS", CHOSEN_SAMPLERS.to_vec()),
            ("ORDERED_VIEWS", ORDERED_VIEWS.to_vec()),
            ("EXCHANGED_ADDS", EXCHANGED_ADDS.to_vec()),
            ("BOUNDED_SCALAR_READS", BOUNDED_SCALAR_READS.to_vec()),
            ("ROUNDED_POINT_SAMPLES", ROUNDED_POINT_SAMPLES.to_vec()),
            ("STRIPPED_GONE", STRIPPED_GONE.to_vec()),
        ];
        for (name, table) in tables {
            let mut seen = std::collections::HashSet::new();
            let twice: Vec<String> = table
                .iter()
                .filter(|&&h| !seen.insert(h))
                .map(|h| format!("{h:016x}"))
                .collect();
            assert!(twice.is_empty(), "{name} names {twice:?} more than once");
        }
    }

    /// [`CUBE_ARRAYS`] names six programs, each with its own sample, and keys only them.
    #[test]
    fn cube_array_samples_are_the_six_lamp_programs_only() {
        assert_eq!(CUBE_ARRAYS.len(), 6);
        let mut keys = std::collections::HashSet::new();
        for &(h, offset) in CUBE_ARRAYS {
            assert_eq!(lowering_of(h).cube_array_sample, cube_arrays_on().then_some(offset), "{h:016x}");
            assert_eq!(lowering_of(h ^ 1).cube_array_sample, None);
            let key = rules_digest(h, None, Rules::default(), false, None);
            if cube_arrays_on() {
                assert!(keys.insert(key), "{h:016x}: its sample has a key of its own");
                assert_ne!(key, rules_digest(h ^ 1, None, Rules::default(), false, None), "{h:016x}");
            }
        }
    }

    #[test]
    fn scoped_and_core_sources_are_disjoint_and_unparsed_rules_stay_empty() {
        let core = crate::sources();
        let scoped = crate::scoped_sources();
        let aux = crate::aux_sources();
        assert!(!core.is_empty());
        assert_eq!(scoped.len(), 10);
        assert_eq!(aux.len(), 4);
        for s in scoped {
            assert!(!core.contains(s), "scoped source leaked into core sources");
            assert!(!aux.contains(s), "scoped source overlapped aux sources");
        }
        for s in aux {
            assert!(!core.contains(s), "aux source leaked into core sources");
        }
        assert_eq!(rules_for(b"not-a-dxbc"), NO_RULES);
    }

    fn cs_program(wave64: bool, threads: [u32; 3]) -> crate::native::NativeProgram {
        crate::native::NativeProgram {
            stage: crate::native::HwStage::Cs,
            wave64,
            vgprs: 0,
            layout: Vec::new(),
            used: Vec::new(),
            io: crate::native::StageIo::Cs(crate::native::ComputeIo { rsrc2: 0, threads }),
            code: 0xBF81_0000u32.to_le_bytes().to_vec(),
        }
    }

    /// On a host of 64-lane waves that may retry a program with the forms for 32 lanes
    /// (AMD RDNA), the scoped sources that retry runs (`own_bits.rs` for a wave64 CS of
    /// more than 32 threads) reach the program's digest; without the retry, as before.
    #[test]
    fn retry_with_wave32_forms_keys_what_the_retry_runs() {
        const UNLISTED: u64 = 0xDEAD_BEEF_CAFE_0002;
        let p = cs_program(true, [64, 1, 1]);
        let own = host_rules_digest(UNLISTED, Some(&p), Rules::default(), false);
        assert_eq!(own, NO_RULES, "a wave64 host alone runs no 32-lane forms for it");
        let retried = host_rules_digest(UNLISTED, Some(&p), Rules::default(), true);
        assert_ne!(retried, own, "the retry runs own_bits.rs, which must reach the key");
        let forced = rules_digest(UNLISTED, Some(&p), Rules::default(), true, None);
        assert_ne!(retried, forced, "both forms are keyed, not only the retry's");
        // A program the 32-lane forms treat the same keeps its digest.
        let small = cs_program(true, [32, 1, 1]);
        assert_eq!(
            host_rules_digest(UNLISTED, Some(&small), Rules::default(), true),
            host_rules_digest(UNLISTED, Some(&small), Rules::default(), false)
        );
    }

    #[test]
    fn tag13_gate_respects_wave64_cs_threads_and_host() {
        const UNLISTED: u64 = 0xDEAD_BEEF_CAFE_0001;
        assert_eq!(rule_of(UNLISTED), None);
        for threads in [[64, 1, 1], [8, 8, 1], [128, 1, 1]] {
            let p = cs_program(true, threads);
            let mut tags = Vec::new();
            let d = rules_digest(UNLISTED, Some(&p), Rules::default(), true, Some(&mut tags));
            assert!(tags.contains(&13), "threads {threads:?} on wave32 host must emit tag 13");
            assert_ne!(d, NO_RULES);

            tags.clear();
            let d_off = rules_digest(UNLISTED, Some(&p), Rules::default(), false, Some(&mut tags));
            assert!(!tags.contains(&13), "wave64 host must not emit tag 13");
            assert_eq!(d_off, NO_RULES);
        }

        let small = cs_program(true, [32, 1, 1]);
        let mut tags = Vec::new();
        let d_small = rules_digest(UNLISTED, Some(&small), Rules::default(), true, Some(&mut tags));
        assert!(!tags.contains(&13));
        assert_eq!(d_small, NO_RULES);

        let w32 = cs_program(false, [64, 1, 1]);
        tags.clear();
        let _ = rules_digest(UNLISTED, Some(&w32), Rules::default(), true, Some(&mut tags));
        assert!(!tags.contains(&13));

        for stage in [crate::native::HwStage::Ps, crate::native::HwStage::Vs] {
            let mut gfx = cs_program(true, [64, 1, 1]);
            gfx.stage = stage;
            gfx.io = crate::native::StageIo::None;
            tags.clear();
            let _ = rules_digest(UNLISTED, Some(&gfx), Rules::default(), true, Some(&mut tags));
            assert!(!tags.contains(&13), "{stage:?} must not emit tag 13");
        }
    }

    #[test]
    fn tag13_includes_local_waves() {
        // `0x1aa247ed3653b616` has `Rule::LocalWaves` which falls back to `own_bits::find`.
        const H: u64 = 0x1aa247ed3653b616;
        assert_eq!(rule_of(H), Some(Rule::LocalWaves));
        let p = cs_program(true, [128, 1, 1]);
        let mut tags = Vec::new();
        let _ = rules_digest(H, Some(&p), Rules::default(), true, Some(&mut tags));
        assert!(tags.contains(&3));
        assert!(tags.contains(&13), "LocalWaves fallback must keep tag 13");
    }

    #[test]
    fn tag12_iff_alike() {
        let p = cs_program(true, [32, 1, 1]);
        let mut tags = Vec::new();
        let _ = rules_digest(ALIKE[0], Some(&p), Rules::default(), false, Some(&mut tags));
        assert!(tags.contains(&4));
        assert!(tags.contains(&12), "ALIKE entry must emit tag 12: {tags:?}");

        tags.clear();
        let _ = rules_digest(0xDEAD_BEEF_CAFE_0002, Some(&p), Rules::default(), false, Some(&mut tags));
        assert!(!tags.contains(&12));
    }

    #[test]
    fn tag11_iff_sites() {
        let h_site = super::super::sites::first_table_hash();
        let p = cs_program(false, [64, 1, 1]);
        let mut tags = Vec::new();
        let _ = rules_digest(h_site, Some(&p), Rules::default(), false, Some(&mut tags));
        assert!(
            tags.contains(&7) && tags.contains(&11) && tags.contains(&17),
            "sites entry must emit tags 7, 11, and 17: {tags:?}"
        );

        tags.clear();
        let _ = rules_digest(0xDEAD_BEEF_CAFE_0003, Some(&p), Rules::default(), false, Some(&mut tags));
        assert!(!tags.contains(&7) && !tags.contains(&11) && !tags.contains(&17));
    }

    #[test]
    fn tags_14_to_17_gate_by_rule_and_code_features() {
        let to_bytes = |words: &[u32]| -> Vec<u8> { words.iter().flat_map(|w| w.to_le_bytes()).collect() };
        const UNLISTED: u64 = 0xDEAD_BEEF_CAFE_0004;

        // Tag 14: Rule::LanePairs on wave64 CS targeting wave32 host (one-wave programs with a
        // loop: `tag14_keys_a_one_wave_program_with_a_loop_on_wave32`).
        let h_pairs = WHOLE
            .iter()
            .find(|(_, r)| *r == Rule::LanePairs)
            .expect("LanePairs rule entry")
            .0;
        let cs64 = cs_program(true, [64, 1, 1]);
        let mut tags = Vec::new();
        let _ = rules_digest(h_pairs, Some(&cs64), Rules::default(), true, Some(&mut tags));
        assert!(tags.contains(&14), "LanePairs wave64 CS on wave32 must emit tag 14: {tags:?}");
        tags.clear();
        let _ = rules_digest(h_pairs, Some(&cs64), Rules::default(), false, Some(&mut tags));
        assert!(!tags.contains(&14), "wave64 host must not emit tag 14: {tags:?}");

        // Tag 15: BVH opcode (`image_bvh64_intersect_ray`: MIMG op 0xE7 => bit 7 in bit 0).
        let mut p_bvh = cs_program(false, [64, 1, 1]);
        p_bvh.code = to_bytes(&[0xF000_0000 | (0x67u32 << 18) | 1, 0x0000_0000, 0xBF81_0000]);
        tags.clear();
        let _ = rules_digest(UNLISTED, Some(&p_bvh), Rules::default(), false, Some(&mut tags));
        assert!(tags.contains(&15) && !tags.contains(&16) && !tags.contains(&17), "{tags:?}");

        // Tag 16: v_perm_b32 / v_movrel*.
        let mut p_perm = cs_program(false, [64, 1, 1]);
        p_perm.code = to_bytes(&[0xD400_0000 | (0x344 << 16), 0x0402_0000, 0xBF81_0000]);
        tags.clear();
        let _ = rules_digest(UNLISTED, Some(&p_perm), Rules::default(), false, Some(&mut tags));
        assert!(tags.contains(&16) && !tags.contains(&15) && !tags.contains(&17), "{tags:?}");

        // Tag 17: backward branch.
        let mut p_loop = cs_program(false, [64, 1, 1]);
        p_loop.code = to_bytes(&[0x0600_0200, 0xBF82_FFFE, 0xBF81_0000]);
        tags.clear();
        let _ = rules_digest(UNLISTED, Some(&p_loop), Rules::default(), false, Some(&mut tags));
        assert!(tags.contains(&17) && !tags.contains(&15) && !tags.contains(&16), "{tags:?}");

        // None program fails closed on code feature tags (15..=17).
        tags.clear();
        let _ = rules_digest(UNLISTED, None, Rules::default(), false, Some(&mut tags));
        assert!(tags.contains(&15) && tags.contains(&16) && tags.contains(&17), "{tags:?}");
    }

    /// A wave64 compute program of one console wave with a loop may take lane pairs once it
    /// is lowered (`emit_forms`), with no rule by hash: `bitcode/pairs.rs` reaches its key on
    /// a 32-lane host, and only there and only for such a program.
    #[test]
    fn tag14_keys_a_one_wave_program_with_a_loop_on_wave32() {
        const UNLISTED: u64 = 0xDEAD_BEEF_CAFE_0005;
        assert_eq!(rule_of(UNLISTED), None);
        let looping = |wave64: bool, threads: [u32; 3]| {
            let mut p = cs_program(wave64, threads);
            // s_nop, s_branch back to it, s_endpgm
            p.code = [0xBF80_0000u32, 0xBF82_FFFE, 0xBF81_0000]
                .iter()
                .flat_map(|w| w.to_le_bytes())
                .collect();
            p
        };
        let tags = |p: &crate::native::NativeProgram, host_wave32: bool| {
            let mut tags = Vec::new();
            let _ = rules_digest(
                UNLISTED,
                Some(p),
                Rules::default(),
                host_wave32,
                Some(&mut tags),
            );
            tags
        };
        // (This tree's shader cache keys on the rules digest itself and keeps no program facts
        // with an entry, so upstream's kept-facts comparison has nothing to check here.)
        for threads in [[64, 1, 1], [8, 8, 1]] {
            let p = looping(true, threads);
            assert!(
                tags(&p, true).contains(&14),
                "{threads:?} on wave32: {:?}",
                tags(&p, true)
            );
            assert!(!tags(&p, false).contains(&14), "{threads:?} on wave64");
        }
        assert!(
            !tags(&looping(true, [128, 1, 1]), true).contains(&14),
            "two console waves"
        );
        assert!(
            !tags(&looping(false, [64, 1, 1]), true).contains(&14),
            "console waves of 32"
        );
        let no_loop = cs_program(true, [64, 1, 1]);
        assert!(!tags(&no_loop, true).contains(&14), "no loop");
    }

    #[test]
    fn flipping_each_scoped_digest_changes_only_matching_programs() {
        let to_bytes = |words: &[u32]| -> Vec<u8> { words.iter().flat_map(|w| w.to_le_bytes()).collect() };
        const UNLISTED: u64 = 0xDEAD_BEEF_CAFE_0011;
        let h_site = super::super::sites::first_table_hash();
        let h_alike = ALIKE[0];
        let h_pairs = WHOLE.iter().find(|(_, r)| *r == Rule::LanePairs).unwrap().0;

        let p_plain = cs_program(false, [64, 1, 1]);
        let p_own_off = cs_program(true, [32, 1, 1]);
        let p_own_on = cs_program(true, [64, 1, 1]);
        let p_pairs = {
            let mut p = cs_program(true, [32, 1, 1]);
            p.code = vec![0x00, 0x00, 0x81, 0xBF]; // s_endpgm
            p
        };
        let mut p_bvh = cs_program(false, [64, 1, 1]);
        p_bvh.code = to_bytes(&[0xF000_0000 | (0x67u32 << 18) | 1, 0x0000_0000, 0xBF81_0000]);
        let mut p_perm = cs_program(false, [64, 1, 1]);
        p_perm.code = to_bytes(&[0xD400_0000 | (0x344 << 16), 0x0402_0000, 0xBF81_0000]);
        let mut p_loop = cs_program(false, [64, 1, 1]);
        p_loop.code = to_bytes(&[0x0600_0200, 0xBF82_FFFE, 0xBF81_0000]);

        let base: [[u8; 32]; 8] = std::array::from_fn(|i| [0x10 + i as u8; 32]);
        let eval = |d: &[[u8; 32]; 8]| -> Vec<[u8; 32]> {
            vec![
                rules_digest_with_scoped(h_site, Some(&p_plain), Rules::default(), true, &d[0], &d[1], &d[2], &d[3], &d[4], &d[5], &d[6], &d[7], None),
                rules_digest_with_scoped(h_alike, Some(&p_own_off), Rules::default(), true, &d[0], &d[1], &d[2], &d[3], &d[4], &d[5], &d[6], &d[7], None),
                rules_digest_with_scoped(UNLISTED, Some(&p_own_on), Rules::default(), true, &d[0], &d[1], &d[2], &d[3], &d[4], &d[5], &d[6], &d[7], None),
                rules_digest_with_scoped(h_pairs, Some(&p_pairs), Rules::default(), true, &d[0], &d[1], &d[2], &d[3], &d[4], &d[5], &d[6], &d[7], None),
                rules_digest_with_scoped(UNLISTED, Some(&p_bvh), Rules::default(), true, &d[0], &d[1], &d[2], &d[3], &d[4], &d[5], &d[6], &d[7], None),
                rules_digest_with_scoped(UNLISTED, Some(&p_perm), Rules::default(), true, &d[0], &d[1], &d[2], &d[3], &d[4], &d[5], &d[6], &d[7], None),
                rules_digest_with_scoped(UNLISTED, Some(&p_loop), Rules::default(), true, &d[0], &d[1], &d[2], &d[3], &d[4], &d[5], &d[6], &d[7], None),
                rules_digest_with_scoped(UNLISTED, Some(&p_plain), Rules::default(), true, &d[0], &d[1], &d[2], &d[3], &d[4], &d[5], &d[6], &d[7], None),
            ]
        };

        let ref_out = eval(&base);
        // Expected changed indices when each scoped module digest flips:
        // 0:rayquery -> [0], 1:sites/plan -> [0], 2:alike -> [1], 3:own_bits -> [2],
        // 4:pairs -> [3], 5:intersect -> [4], 6:perm -> [5], 7:counted -> [0, 6]
        let expected: [&[usize]; 8] = [&[0], &[0], &[1], &[2], &[3], &[4], &[5], &[0, 6]];
        for (slot, want_changed) in expected.iter().enumerate() {
            let mut mutated = base;
            mutated[slot][0] ^= 1;
            let got = eval(&mutated);
            for (idx, (g, r)) in got.iter().zip(ref_out.iter()).enumerate() {
                assert_eq!(
                    g != r,
                    want_changed.contains(&idx),
                    "slot {slot} flip mismatched at program index {idx}"
                );
            }
        }
    }

    /// #3683's three-bucket flip test, kept beside #3875's eight-bucket one (merge of
    /// both): the other five scoped digests are held fixed.
    #[test]
    fn flipping_rayquery_alike_own_bits_changes_only_matching_programs() {
        const UNLISTED: u64 = 0xDEAD_BEEF_CAFE_0010;
        let h_site = super::super::sites::first_table_hash();
        let h_alike = ALIKE[0];
        let p_w32 = cs_program(false, [64, 1, 1]);
        let p_own_off = cs_program(true, [32, 1, 1]);
        let p_own_on = cs_program(true, [64, 1, 1]);

        let d_rq0 = [0x11u8; 32];
        let d_al0 = [0x22u8; 32];
        let d_ob0 = [0x33u8; 32];
        let flip = |mut d: [u8; 32]| {
            d[0] ^= 1;
            d
        };
        let compute = |h, p: &crate::native::NativeProgram, hw32, rq: &[u8; 32], al: &[u8; 32], ob: &[u8; 32]| {
            let k = [0x44u8; 32];
            rules_digest_with_scoped(h, Some(p), Rules::default(), hw32, rq, &k, al, ob, &k, &k, &k, &k, None)
        };
        let baseline = [
            compute(h_site, &p_w32, true, &d_rq0, &d_al0, &d_ob0),
            compute(h_alike, &p_own_off, true, &d_rq0, &d_al0, &d_ob0),
            compute(UNLISTED, &p_own_on, true, &d_rq0, &d_al0, &d_ob0),
            compute(UNLISTED, &p_w32, true, &d_rq0, &d_al0, &d_ob0),
        ];

        let after_rq = [
            compute(h_site, &p_w32, true, &flip(d_rq0), &d_al0, &d_ob0),
            compute(h_alike, &p_own_off, true, &flip(d_rq0), &d_al0, &d_ob0),
            compute(UNLISTED, &p_own_on, true, &flip(d_rq0), &d_al0, &d_ob0),
            compute(UNLISTED, &p_w32, true, &flip(d_rq0), &d_al0, &d_ob0),
        ];
        assert_ne!(after_rq[0], baseline[0]);
        assert_eq!(after_rq[1..], baseline[1..]);

        let after_al = [
            compute(h_site, &p_w32, true, &d_rq0, &flip(d_al0), &d_ob0),
            compute(h_alike, &p_own_off, true, &d_rq0, &flip(d_al0), &d_ob0),
            compute(UNLISTED, &p_own_on, true, &d_rq0, &flip(d_al0), &d_ob0),
            compute(UNLISTED, &p_w32, true, &d_rq0, &flip(d_al0), &d_ob0),
        ];
        assert_ne!(after_al[1], baseline[1]);
        assert_eq!(after_al[0], baseline[0]);
        assert_eq!(after_al[2..], baseline[2..]);

        let after_ob = [
            compute(h_site, &p_w32, true, &d_rq0, &d_al0, &flip(d_ob0)),
            compute(h_alike, &p_own_off, true, &d_rq0, &d_al0, &flip(d_ob0)),
            compute(UNLISTED, &p_own_on, true, &d_rq0, &d_al0, &flip(d_ob0)),
            compute(UNLISTED, &p_w32, true, &d_rq0, &d_al0, &flip(d_ob0)),
        ];
        assert_ne!(after_ob[2], baseline[2]);
        assert_eq!(after_ob[..2], baseline[..2]);
        assert_eq!(after_ob[3], baseline[3]);

        let w64_base = compute(UNLISTED, &p_own_on, false, &d_rq0, &d_al0, &d_ob0);
        let w64_flip = compute(UNLISTED, &p_own_on, false, &d_rq0, &d_al0, &flip(d_ob0));
        assert_eq!(w64_flip, w64_base);
    }

    #[test]
    fn digest_injective_over_tables() {
        let mut all_hashes: Vec<u64> = WHOLE
            .iter()
            .map(|e| e.0)
            .chain(OWN_BARRIERS.iter().map(|e| e.0))
            .chain(IDLE_LDS_READS.iter().copied())
            .chain(ALIKE.iter().copied())
            .chain(HALF_WAVE_LDS.iter().copied())
            .chain(BATCHED_LANE_READS.iter().copied())
            .chain(COUNTED_VIEWS.iter().copied())
            .chain(CHOSEN_SAMPLERS.iter().copied())
            .chain(ORDERED_VIEWS.iter().copied())
            .chain(EXCHANGED_ADDS.iter().copied())
            .chain(STRIPPED_GONE.iter().copied())
            .chain(UINT_TILE_LISTS.iter().copied())
            .chain(UINT_CASCADES.iter().copied())
            .chain(super::super::sites::table_hashes())
            .collect();
        all_hashes.sort_unstable();
        all_hashes.dedup();

        let site_digest = |h: u64| -> Option<[u8; 32]> {
            let mut f = Feed(blake3::Hasher::new());
            super::super::sites::feed(h, &mut f).then(|| *f.0.finalize().as_bytes())
        };
        let mut rows: Vec<(u64, [u8; 32])> = all_hashes
            .into_iter()
            .map(|h| (h, rules_digest(h, None, Rules::default(), false, None)))
            .collect();
        for i in 0..rows.len() {
            for j in (i + 1)..rows.len() {
                let (h1, d1) = rows[i];
                let (h2, d2) = rows[j];
                let eq_vals = rule_of(h1) == rule_of(h2)
                    && lowering_of(h1) == lowering_of(h2)
                    && idle_lds_reads_of(h1) == idle_lds_reads_of(h2)
                    && stripped_gone_of(h1) == stripped_gone_of(h2)
                    && site_digest(h1) == site_digest(h2);
                assert_eq!(d1 == d2, eq_vals, "digest equality mismatch for {h1:#018x} vs {h2:#018x}");
            }
        }
        rows.clear();
    }

    /// The decoration blur's two programs, and no other, read their table's SRV with bounds.
    #[test]
    fn bounded_scalar_reads_name_the_decoration_blur_only() {
        for h in [0xfd67_a8f1_ed9d_bd52, 0x99c7_7b68_6a2d_332c] {
            let on = Lowering { bounded_scalar_reads: true, ..Lowering::default() };
            assert_eq!(lowering_of(h), on, "{h:016x}");
        }
        assert!(!lowering_of(0xfd67_a8f1_ed9d_bd53).bounded_scalar_reads);
        assert_eq!(BOUNDED_SCALAR_READS.len(), 2);
    }

    /// The two atmospheric gathers, and no other, take a loop limit of their own, above the
    /// console's 10,000 passes; nothing else about their lowering changes.
    #[test]
    fn console_bounded_loops_name_the_two_gathers_only() {
        for h in [0x1369_8681_2880_cead, 0x7c14_19b5_888b_6d38] {
            let l = lowering_of(h);
            assert!(l.loop_limit.is_some_and(|k| k > 10_000), "{h:016x}");
            assert_eq!(Lowering { loop_limit: None, ..l }, Lowering::default(), "{h:016x}");
        }
        assert_eq!(lowering_of(0x1369_8681_2880_ceae).loop_limit, None);
        assert_eq!(CONSOLE_BOUNDED_LOOPS.len(), 2);
    }
}

#[cfg(test)]
mod local_wave_body_tests {
    use super::*;

    /// The three `CS_GenerateShadowMasks*` `WaveWide` programs keep their shadow-sampling body
    /// wave-local on Wave32 while preserving full 64-lane `WaveWide` epilogues (PR #1850).
    #[test]
    fn local_wave_body_names_the_three_shadow_mask_programs_only() {
        let expected = [
            (0x0a5ecfee6b79e13b, 0x1138, 0x7040),
            (0xbc76_c37f_9fa3_672b, 0x1108, 0x7010),
            (0x12b0_005a_30bc_18a9, 0x12a0, 0x6fb0),
        ];
        assert_eq!(LOCAL_WAVE_BODY.len(), expected.len());
        for (h, from, to) in expected {
            assert!(from < to && from % 4 == 0 && to % 4 == 0, "{h:016x}");
            assert_eq!(rule_of(h), Some(Rule::WaveWide), "{h:016x}");
            assert!(LOCAL_WAVE_BODY.contains(&(h, from, to)), "{h:016x}");
            // Opt-in: off unless `LARP_LOCAL_WAVE_BODY=1` (unset in tests).
            assert_eq!(lowering_of(h).local_wave_body.is_some(), local_wave_body(), "{h:016x}");
        }
        assert_eq!(lowering_of(0x0a5ecfee6b79e13c).local_wave_body, None);
    }
}

#[cfg(test)]
mod pairs_first_tests {
    use super::*;

    /// The three mothercore programs try lane pairs first on a host of 32-lane waves only, and
    /// keep their own `WHOLE` rule (or none) for where lane pairs are refused.
    #[test]
    fn pairs_first_is_for_32_lane_hosts_and_keeps_the_programs_own_rules() {
        for h in PAIRS_FIRST_ON_WAVE32 {
            assert!(pairs_first_of(h, true), "{h:016x}");
            assert!(!pairs_first_of(h, false), "{h:016x}");
            assert_ne!(rule_of(h), Some(Rule::LanePairs), "{h:016x}");
        }
        assert_eq!(rule_of(0xe4a9_f58e_3acf_cf7b), Some(Rule::ConsoleBranches));
        assert_eq!(rule_of(0x2561_af95_77c4_7289), Some(Rule::WaveWideMade));
        assert!(!pairs_first_of(0xdead_beef_cafe_0001, true));
    }
}

#[cfg(test)]
mod shadow_classify_tests {
    use super::{CODE, HAZE_TIGHT_HISTORY, RT_SHADOW_DENOISE, SHADOW_CLASSIFY, SUN_TILE_PACK};

    /// The words of a rule as text, decoded with room behind them for their branches' targets.
    fn texts(words: &[u32]) -> Vec<String> {
        let mut bytes: Vec<u8> = words.iter().flat_map(|w| w.to_le_bytes()).collect();
        let n = bytes.len();
        for _ in 0..1024 {
            bytes.extend(super::S_NOP.to_le_bytes());
        }
        bytes.extend(0xBF81_0000u32.to_le_bytes());
        let ins = crate::gfx10::decode(&bytes).unwrap();
        ins.iter().filter(|i| i.offset < n).map(|i| i.text(true)).collect()
    }

    /// Where each `s_cbranch_execz` of a rule lands in the program's code.
    fn targets(r: &super::Code) -> Vec<usize> {
        r.words
            .iter()
            .enumerate()
            .filter(|(_, w)| *w >> 16 == 0xBF88)
            .map(|(k, &w)| (r.from as i64 + 4 * k as i64 + 4 + 4 * i64::from(w as u16 as i16)) as usize)
            .collect()
    }

    /// Six stretches in each count program, three in each write program; the words decode as
    /// the comments say, and every branch lands where the title's own branch there does (the
    /// label after the clear, the program's `s_endpgm`, the write programs' label after the sum).
    #[test]
    fn the_words_decode_as_named_and_branch_to_the_titles_labels() {
        assert_eq!(SHADOW_CLASSIFY.len(), 18);
        let programs = [
            (4864, 0x42c4_d6d2_d42c_eca5, vec![0xf30, 0x1240, 0x1240]),
            (4800, 0xf674_d57a_15df_1e2c, vec![0xf20, 0x1230, 0x1230]),
            (4544, 0xd906_e19b_df67_973c, vec![0xf2c, 0x1054]),
            (4544, 0x4fdb_e2f0_c8d3_ea21, vec![0xf1c, 0x1044]),
        ];
        for (len, fnv, want) in programs {
            let rules: Vec<_> = SHADOW_CLASSIFY.iter().filter(|r| r.len == len && r.fnv == fnv).collect();
            assert!(rules.iter().all(|r| r.every_host && r.words.len() * 4 <= r.to - r.from && r.to <= len));
            assert!(rules.windows(2).all(|w| w[0].to <= w[1].from), "in order, apart");
            assert_eq!(texts(rules[0].words), ["s_nop 0x0000"], "the early-out");
            let clear = texts(rules[1].words);
            assert_eq!(clear[2..6], ["s_or_saveexec_b64 s[0:1], -1", "v_cmp_eq_u32 vcc, 0, v0", "s_mov_b64 exec, vcc", clear[5].as_str()]);
            assert!(clear[5].starts_with("s_cbranch_execz"));
            assert_eq!(rules.iter().flat_map(|r| targets(r)).collect::<Vec<_>>(), want, "{fnv:#x}");
        }
        assert_eq!(texts(&[super::CLASSIFY_LIVE_MARK]), ["v_mov_b32 v4, 64"]);
        assert_eq!(texts(&super::CLASSIFY_COUNT_STORE)[5], "ds_write_b32 v4, v4 offset:3072");
        assert_eq!(texts(&super::CLASSIFY_SUM_EXEC)[..2], ["s_mov_b64 s[0:1], exec", "s_mov_b64 exec, vcc"]);
        let write = texts(&super::CLASSIFY_WRITE_IF_LIVE);
        assert_eq!(write[0], "ds_read_b32 v0, v1 offset:3040");
        assert_eq!(write[2], "v_cmpx_ne_u32 exec, 0, v0");
        assert_eq!(write[4], "s_movk_i32 s4, 0x0c80");
        // the mark the count store writes (64 + 3072) is the one the results test reads (0x60 +
        // 3040), inside the counters thread 0 clears (0xc00 + 4 * 0..32)
        assert_eq!(64 + 3072, 0x60 + 3040);
        assert!((0xc00..0xc80).contains(&(64 + 3072)));
    }

    /// No other rule of the tables touches these four programs.
    #[test]
    fn no_other_rule_has_these_programs() {
        for r in SHADOW_CLASSIFY {
            assert!(
                !CODE.iter().chain(SUN_TILE_PACK).chain(HAZE_TIGHT_HISTORY).chain(RT_SHADOW_DENOISE).any(|o| o.len == r.len && o.fnv == r.fnv)
            );
        }
    }

    /// Off unless asked: without the variable no program has these rules.
    #[test]
    fn off_by_default() {
        if std::env::var_os("LARP_SHADOW_CLASSIFY_FIX").is_none() {
            assert!(!super::shadow_classify_fix());
        }
    }
}

#[cfg(test)]
mod full_res_tests {
    use super::{CODE, HAZE_TIGHT_HISTORY, LDS_BYTES, REFLECTIONS, RT_SHADOW_DENOISE, SHADOW_CLASSIFY, SUN_TILE_PACK, WATER_RESOLVE};

    /// The larger group memory goes with the rules that keep more there, for those programs alone,
    /// and never below what a header allocates. (The rules themselves: `tests/reflections_full_res.rs`.)
    #[test]
    fn larger_group_memory_goes_with_the_reflection_rules() {
        let header = crate::native::ComputeIo { rsrc2: 3 << 15, threads: [8, 8, 1] };
        for &(len, fnv, bytes) in LDS_BYTES {
            assert!(REFLECTIONS.iter().any(|r| r.len == len && r.fnv == fnv && r.every_host));
            if std::env::var_os("LARP_REFLECTION_FULL_RES").is_none() {
                assert_eq!(super::lds_rule(len, fnv), Some(bytes));
            }
            assert_eq!(super::lds_rule(len, fnv ^ 1), None);
            assert!(bytes > header.lds_bytes());
        }
        // code of no listed program keeps its header's
        for len in [0, 6272, 8512] {
            assert_eq!(super::lds_bytes(&vec![0; len], &header), 1536);
        }
    }

    /// No other table has rules for these programs, and the two tables none in common.
    #[test]
    fn no_other_rule_has_these_programs() {
        for r in REFLECTIONS.iter().chain(WATER_RESOLVE) {
            assert!(!CODE.iter().chain(SUN_TILE_PACK).chain(HAZE_TIGHT_HISTORY).chain(RT_SHADOW_DENOISE).chain(SHADOW_CLASSIFY).any(|o| o.len == r.len && o.fnv == r.fnv));
        }
        for r in WATER_RESOLVE {
            assert!(!REFLECTIONS.iter().any(|o| o.len == r.len && o.fnv == r.fnv));
        }
    }

    /// On unless asked off.
    #[test]
    fn on_by_default() {
        if std::env::var_os("LARP_REFLECTION_FULL_RES").is_none() {
            assert!(super::reflections_full_res());
        }
        if std::env::var_os("LARP_WATER_FULL_RES").is_none() {
            assert!(super::water_full_res());
        }
    }

    /// The atlas's layout is off unless asked: then no program has its rules or its lowering, and
    /// its two lists name nine programs apart, none another table's.
    #[test]
    fn the_shadow_atlas_is_off_by_default_and_nine_programs_apart() {
        use super::{SHADOW_ATLAS, SHADOW_ATLAS_LAYOUT};
        if std::env::var_os("LARP_SHADOW_ATLAS_LAYOUT").is_none() {
            assert!(!super::shadow_atlas_layout());
            for &h in SHADOW_ATLAS_LAYOUT {
                assert!(!super::lowering_of(h).shadow_atlas);
            }
        }
        assert_eq!(SHADOW_ATLAS_LAYOUT.len(), 7);
        let mut written: Vec<(usize, u64)> = SHADOW_ATLAS.iter().map(|r| (r.len, r.fnv)).collect();
        written.dedup();
        assert_eq!(written.len(), 2);
        for r in SHADOW_ATLAS {
            assert!(r.every_host && r.from < r.to && r.to <= r.len && r.words.len() * 4 <= r.to - r.from);
            assert!(!CODE.iter().chain(SUN_TILE_PACK).chain(HAZE_TIGHT_HISTORY).chain(RT_SHADOW_DENOISE).chain(SHADOW_CLASSIFY).chain(REFLECTIONS).chain(WATER_RESOLVE).any(|o| o.len == r.len && o.fnv == r.fnv));
        }
    }
}
