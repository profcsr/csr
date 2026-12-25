//! Xbox Series shaders to host shaders.
//!
//! An Xbox Series shader is a standard DXBC container ([`dxbc`]). Its `DXIL`
//! part ([`dxil`]) may carry Xbox additions around the LLVM bitcode: an
//! `XDAT` table before it indexing blobs after it, among them `xbop`
//! (compiler options) and the zlib-compressed GFX10 code. The bitcode may use
//! console-only intrinsics, so the GFX10 code is translated in general.

pub mod bvh;
pub mod dxbc;
pub mod dxil;
pub mod emit;
pub mod gfx10;
pub mod io;
pub mod ir;
pub mod native;
pub mod resource;
pub(crate) mod scope;
pub mod spill;
pub mod structure;

pub use dxbc::{Container, FourCC, Part};
pub use dxil::{DxilProgram, ShaderKind, XboxExtras};
pub use native::{
    HwStage, NativeProgram, ResourceType, RootParam, RootType, UsedResource, native_programs,
};

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum ShaderError {
    #[error("not a DXBC container")]
    NotDxbc,
    #[error("malformed shader: {0}")]
    Malformed(&'static str),
    #[error("GFX10 code at {offset:#x}: {reason}")]
    Isa { offset: usize, reason: &'static str },
    /// Valid code the translator cannot handle yet: an opcode name or a construct.
    #[error("GFX10 code at {offset:#x}: {what} is not supported")]
    Unsupported { offset: usize, what: &'static str },
}

/// Subsystem sources included per-program via [`emit::rules_for`] rather than
/// hashing them into every shader's global key (`emit/rayquery.rs` and
/// `emit/sites/plan.rs` for inline ray-query sites, `emit/alike.rs` for
/// `by_hash::ALIKE`, `emit/own_bits.rs` for wave64 CS > 32 threads on wave32
/// hosts, `emit/bitcode/pairs.rs` for `Rule::LanePairs` and for a one-wave
/// wave64 CS with a loop on wave32 hosts, `emit/intersect.rs`
/// for BVH ray-intersection opcodes, `emit/lower/perm.rs` for `v_perm_b32` /
/// `v_movrel*`, and `emit/counted.rs` for shaders with backward branches).
pub(crate) const SCOPED_ALIKE: &str = include_str!("emit/alike.rs");
pub(crate) const SCOPED_OWN_BITS: &str = include_str!("emit/own_bits.rs");
pub(crate) const SCOPED_RAYQUERY: &str = include_str!("emit/rayquery.rs");
pub(crate) const SCOPED_SITES_PLAN: &str = include_str!("emit/sites/plan.rs");
/// larp-more-better's site machinery and its lowering (`LARP_SHADER_SITES=lmb`,
/// `emit::sites_lmb`), keyed for the programs substituted there only.
pub(crate) const SCOPED_SITES_LMB: &str = include_str!("emit/sites_lmb.rs");
pub(crate) const SCOPED_RAYQUERY_LMB: &str = include_str!("emit/rayquery_lmb.rs");
pub(crate) const SCOPED_PAIRS: &str = include_str!("emit/bitcode/pairs.rs");
pub(crate) const SCOPED_INTERSECT: &str = include_str!("emit/intersect.rs");
pub(crate) const SCOPED_PERM: &str = include_str!("emit/lower/perm.rs");
pub(crate) const SCOPED_COUNTED: &str = include_str!("emit/counted.rs");

/// The translator's core sources, by which translations kept on disk tell
/// whether this translator made them (`larp-gpu` `shader_cache`): a
/// rebuild that changed no file here keeps them (the fork larp-amd,
/// 4436f8f1).
///
/// Excluded here (all verified in `tests/sources.rs`):
/// - Data files of rules by hash (`emit/by_hash/*.rs`, `emit/sites/table.rs`,
///   `emit/sites_lmb/table.rs` and its entry files): keyed per program via [`emit::rules_for`].
/// - Scoped subsystem implementations ([`scoped_sources`]): keyed per matching
///   program inside [`emit::rules_for`].
/// - Auxiliary/test/non-translator sources ([`aux_sources`]): never executed
///   by [`emit::translate`] or [`emit::translate_quad_masked`].
pub fn sources() -> &'static [&'static str] {
    &[
        include_str!("bvh.rs"),
        include_str!("dxbc.rs"),
        include_str!("dxil.rs"),
        include_str!("emit/bitcode.rs"),
        include_str!("emit/bitcode/opt.rs"),
        include_str!("emit/bitcode/opt/lanes.rs"),
        include_str!("emit/bitcode/opt/lmb_guards.rs"),
        include_str!("emit/bitcode/opt/packed.rs"),
        include_str!("emit/bitcode/opt/road.rs"),
        include_str!("emit/bitcode/opt/widen.rs"),
        include_str!("emit/bitcode/uniform.rs"),
        include_str!("emit/by_hash.rs"),
        include_str!("emit/container.rs"),
        include_str!("emit/exact_trig.rs"),
        include_str!("emit/fast_fp_list.rs"),
        include_str!("emit/gi_fill.rs"),
        include_str!("emit/halves.rs"),
        include_str!("emit/handed.rs"),
        include_str!("emit/lower.rs"),
        include_str!("emit/made.rs"),
        include_str!("emit/meshexact.rs"),
        include_str!("emit/lower/meshcounts.rs"),
        include_str!("emit/mod.rs"),
        include_str!("emit/sampler.rs"),
        include_str!("emit/shader.rs"),
        include_str!("emit/sites.rs"),
        include_str!("emit/threading.rs"),
        include_str!("emit/wave.rs"),
        include_str!("gfx10/fields.rs"),
        include_str!("gfx10/mod.rs"),
        include_str!("gfx10/opcodes.rs"),
        include_str!("gfx10/sp3.rs"),
        include_str!("io.rs"),
        include_str!("ir.rs"),
        include_str!("lib.rs"),
        include_str!("native.rs"),
        include_str!("resource.rs"),
        include_str!("scope.rs"),
        include_str!("spill.rs"),
        include_str!("structure.rs"),
    ]
}

/// Optional translation subsystems hashed per-program in [`emit::rules_for`]
/// rather than globally in [`sources`].
pub fn scoped_sources() -> &'static [&'static str] {
    &[
        SCOPED_ALIKE,
        SCOPED_OWN_BITS,
        SCOPED_RAYQUERY,
        SCOPED_SITES_PLAN,
        SCOPED_SITES_LMB,
        SCOPED_RAYQUERY_LMB,
        SCOPED_PAIRS,
        SCOPED_INTERSECT,
        SCOPED_PERM,
        SCOPED_COUNTED,
    ]
}

/// Crate source files outside shader translation (`emit::translate` /
/// `emit::translate_quad_masked`): offline tests, host D3D12 test runner,
/// DXIL validator wrapper, and the synthetic geometry shader `rect_list_gs`.
pub fn aux_sources() -> &'static [&'static str] {
    &[
        include_str!("emit/buffer_tests.rs"),
        include_str!("emit/host.rs"),
        include_str!("emit/rect.rs"),
        include_str!("emit/validator.rs"),
    ]
}

/// The switches the translation of a shader reads (`LARP_...`): part of
/// what a kept translation was made with.
pub const SWITCHES: &[&str] = &[
    "LARP_BVH_FENCES",
    "LARP_COHERENT_VIEWS",
    "LARP_DEFER_DISCARDS",
    "LARP_EXECZ_BARRIER",
    "LARP_HEAP_FIRST_LANE",
    "LARP_HEAP_NONUNIFORM",
    "LARP_HOST_WAVE",
    "LARP_JOIN_EDGES",
    "LARP_KILLS_GO_ON",
    "LARP_LOOP_EXIT",
    "LARP_LOOP_EXIT_JUMPS",
    "LARP_LOOP_REPORT",
    "LARP_ONE_WAVE_PAIRS",
    "LARP_RAY_EXTENT_BITS",
    "LARP_SHADER_LOOP_LIMIT",
    "LARP_SHADER_NATIVE16",
    "LARP_SHADER_OPT",
    "LARP_VEC_SBUFFER",
    // The f16 narrowing's form (`emit/lower.rs`, `f16_short`).
    "LARP_F16_SHORT",
    // Fast-math flags on f32 arithmetic (`emit::fast_fp`).
    "LARP_FAST_FP",
    // Constant buffer views marked in the table of strides, other heap
    // slots read by index as zeros (`emit::cbv_sentinel_on`, AMD hosts).
    "LARP_AMD_CBV_SENTINEL",
    // A compared static sampler's reduction (`emit::cmp_sampler_fix`).
    "LARP_CMP_SAMPLER_FIX",
    // larpcity #3758's CFG simplification, by step (`emit::cfg_simplify`).
    "LARP_SHADER_CFG_SIMPLIFY",
    "LARP_SHADER_LOOP_CAPS",
    // Programs that keep a guard of a million passes under `LARP_SHADER_LOOP_CAPS=none`
    // (`emit::loop_guarded`).
    "LARP_SHADER_LOOP_GUARD",
    // Build 82's opt-in clean-up passes, by part (`emit::opt_extra`).
    "LARP_SHADER_OPT_CLEAN",
    "LARP_SHADER_OPT_LOADS",
    // The RDNA 3/4 compiler workarounds (`emit::amd_newer_fixes`; its default follows the
    // host, keyed as it comes out in `larp_gpu`'s shader cache).
    "LARP_AMD_NEWER_FIXES",
    // Edynu's JUMPS and TAILS (`emit::opt_extra`).
    "LARP_SHADER_OPT_EDYNU",
    // Build 90: tabled raw views read the shift packed into their t252 word
    // again instead of t253 (`emit::table_shift_packed`, larpcity #6436).
    "LARP_TABLE_SHIFT_PACKED",
    // Build 92 (from jaxe): native FMax/FMin on AMD RDNA (`emit::rdna_float_minmax`; its
    // effective value, which follows the host, in `emit::jaxe92_key`).
    "LARP_RDNA_FLOAT_MINMAX",
    // Build 92 (from jaxe): first-lane reads of wave-uniform loads in compute programs
    // (`emit::uniform_loads`).
    "LARP_SHADER_UNIFORM_LOADS",
    // Build 92 (from jaxe): `[WaveSize(32)]` on mesh programs, RDNA 4 by default
    // (`emit::mesh_wave32`; its effective value in `emit::jaxe92_key`).
    "LARP_MESH_WAVE32",
    // Build 105: larp-more-better's ray-tracing site table and its ray-query lowering
    // (`emit::sites_lmb_on`, `LARP_SHADER_SITES=lmb`; off by default, on in the native pack unless `=larp`).
    "LARP_SHADER_SITES",
    // Build 118: numbers of lane masks with lanes elsewhere at 64 lanes (`emit::mask_numbers`;
    // on unless `=0`).
    "LARP_MASK_NUMBERS",
    // Build 131: committed triangle-only ray-query getters read only on a triangle hit
    // (`emit::rq_committed_guard`, vodka 6a180282b7; on unless `=0`).
    "LARP_RQ_COMMITTED_GUARD",
    // Build 131: branches on plain conditions on every AMD host (`emit::amd_plain_branches`,
    // vodka #3969; its effective value in `emit::jaxe92_key`).
    "LARP_AMD_PLAIN_BRANCHES",
    // Build 119: larp-more-better's exact translator rules, by part (`emit::lmb_opt`; off by
    // default): `legacy` (legacy-multiply zero tests that cannot hold), `whole` (by-hash forms
    // for console wave64 compute programs on 32-lane hosts), `rcp` (the console's `v_rcp_f32`
    // as an `arcp` divide, RDNA 2 hosts; its effective value in `emit::jaxe92_key`).
    "LARP_SHADER_LMB_OPT",
    // Build 120: vodka #3801's start for the pixels without history of the title's temporal
    // pass of bounced light (`emit::gi_fill`; off by default, the F10 row's value keyed per
    // program).
    "LARP_GI_DISOCCLUSION_FIX",
    // vodka 0.9.0's gradients for the road material's normal reads (`emit::bitcode::opt::road`; off by default, keyed per program).
    "LARP_ROAD_NORMAL_GRADIENTS",
    // Build 121: larpcity #6596's value placement in compute programs (`emit::opt_extra`,
    // `value_place`; on unless `=0`).
    "LARP_SHADER_VALUE_PLACE",
    // Build 121: UAV fences only at the group barriers that can order a memory access
    // (`emit::uav_fence_needed`, after funk 93d98a48b1; off by default).
    "LARP_SHADER_UAV_FENCE_NEEDED",
    // Build 121: one load per 16-byte constant buffer row (`emit::cb_row_once`, funk 61bb4031ad
    // and adbb613ee7; off by default).
    "LARP_SHADER_CB_ROW_ONCE",
    // Build 123: one read of another lane's value for one value and lane across blocks
    // (`emit::opt_extra`, `dedup_lanes`, tequila 960efe5db8; off by default).
    "LARP_SHADER_DEDUP_QUAD_LANES",
    // Build 123: readers of one half of a packed word read that half, raw reads narrowed after
    // the last dead-code pass (`emit::opt_extra`, `dead_chan_narrow`, tequila 960efe5db8; off by
    // default).
    "LARP_SHADER_DEAD_CHAN_NARROW",
    // Build 123: LDS accesses at addresses derived from the group id bounds-checked against the
    // title's LDS (`emit::lds_bounds`, larp-more-better 5c6340cd22; off by default).
    "LARP_SHADER_LDS_BOUNDS",
    // Build 123: an integer median's two constant operands first, so it folds to a clamp
    // (`emit::gfx10_idioms`, after tequila 960efe5db8; off by default).
    "LARP_SHADER_GFX10_IDIOMS",
    // Batch D (launcher option, off by default): vodka #3953's fast-math list, RDNA 2 hosts
    // (`emit::fast_fp_list`; its value as this host takes it in `emit::jaxe92_key`).
    "LARP_SHADER_FAST_FP_LIST",
    // Batch D (launcher option, off by default): one-wave compute groups as host groups of two
    // (`bitcode::opt::widen`, tequila 960efe5db8).
    "LARP_WIDEN_32_GROUPS",
    // The water resolve's fallback taps check the ray ID's invalid bit (`emit::by_hash`
    // `LARP_WATER_UNWRITTEN`, vodka 0.7.1; a picture option, off unless `1`).
    "LARP_WATER_UNWRITTEN",
    // Build 126 batch (on unless `=0` since build 132): a gather at a named level honours its
    // static sampler's bias, levels and border, the view's last level and a 2D array's slice
    // (`emit::gather4_sampler`, forge b824b0d278, Legend eab812d).
    "LARP_SHADER_GATHER4_SAMPLER",
    // Build 126 batch (on unless `=0` since build 132): `s_add_i32`/`s_sub_i32` set SCC to
    // their signed overflow (`emit::add_sub_overflow`, forge ebee99cfb5).
    "LARP_SHADER_ADD_SUB_OVERFLOW",
    // Build 126 batch (off by default): mesh maxima down to the lane count
    // (`emit::mesh_thread_bounds`, vodka).
    "LARP_MESH_THREAD_BOUNDS",
    // Build 126 batch (off by default): mesh programs' own output counts, `1` live, `verify`
    // compared offline with the maxima form left live (`emit::meshexact`, vodka b7669275c4).
    "LARP_MESH_EXACT",
    // Build 128 (off by default): `v_sin_f32` / `v_cos_f32` as the nearest f32 to the sine and
    // cosine in turns, an f64 series (`emit::exact_trig`, after PengVIn's `turns.rs`); build
    // 130: `all_fast`, the console's operand to the host's own turns instruction on AMD RDNA 2
    // (keyed by host in `emit::jaxe92_key`).
    "LARP_EXACT_TRIG",
    // The picture options that rewrite title programs by hash (`emit::by_hash`; each off unless `1`): the tiled shadow
    // classifiers' tile lists kept whole, the local-light shadow denoiser's sum divided by 9, the haze history held
    // tighter. In the pack's key, so that a pack made without one is remade with it (launcher picture options).
    "LARP_SHADOW_CLASSIFY_FIX",
    "LARP_RT_SHADOW_DENOISE_FIX",
    "LARP_HAZE_TIGHT_HISTORY",
    // The reflections' temporal resolves and spatial filters, and the water's second resolve, made
    // right for reflections traced at full resolution (`emit::by_hash`, `REFLECTIONS` and
    // `WATER_RESOLVE`, from larp-more-better v0.8.1 / VODKA #902 / #533 and tequila; on unless `=0`;
    // the console's code at half resolution).
    "LARP_REFLECTION_FULL_RES",
    "LARP_WATER_FULL_RES",
    // The local RT shadows' atlas in one layout for its nine programs (`emit::by_hash`,
    // `SHADOW_ATLAS` and `SHADOW_ATLAS_LAYOUT`, from larp-more-better v0.8.1 and tequila after
    // Vodka; off unless `=1`: a picture change above the console's setting).
    "LARP_SHADOW_ATLAS_LAYOUT",
    // Read by the translation too, so in the key when set (`tests/switches_keyed.rs`): the sun's tile
    // byte packed as the console stores it and the lamps' cube arrays (`emit::by_hash`, on unless
    // `=0`), the local wave body and lane pairs first on 32-lane hosts (`emit::by_hash`), the host's
    // float rules and native halves (`emit::lower`), quads without live lanes (`emit`).
    "LARP_SUN_TILE_PACK",
    "LARP_CUBE_ARRAYS",
    "LARP_LOCAL_WAVE_BODY",
    "LARP_WAVE32_PAIRS_FIRST",
    "LARP_HOST_FLOAT",
    "LARP_HOST_NATIVE_F16",
    "LARP_NO_LIVE_QUADS",
];

/// `LARP_SHADER_NATIVE16=1` (from VIctory; off by default, keyed in the shader cache by
/// [`SWITCHES`]): the f32 to f16 narrowing of 16-bit float results (the console's `v_*_f16`,
/// `v_pk_*_f16`, `v_cvt_f16_f32` in round-to-nearest mode) is the host's IEEE `fptrunc` to a native
/// half, in place of a rounding on the bits of some 50 integer operations. Same bits: IEEE
/// round to nearest even, half denormals kept, f32 denormals and overflow as the bit rounding
/// makes them, NaN still made on the bits (its payload's top, quieted). The program then uses
/// native 16-bit types (shader model 6.6, `UseNativeLowPrecision`). Read once.
pub fn native16() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var("LARP_SHADER_NATIVE16").is_ok_and(|v| v.trim() == "1"))
}
