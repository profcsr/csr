// The entries of `by_hash::WHOLE_LMB` (`LARP_SHADER_LMB_OPT=whole`): larp-more-better's
// `by_hash/whole.rs` entries (v0.6.3, e605cbd; larp-frontier lineage, GPL-3.0-or-later) for
// programs [`WHOLE`] does not name. Read only on a host whose own widest waves are 32 lanes;
// what each rule means: `Rule` in `by_hash.rs`. Data only. Left out: CS_Visibility
// (369cbe906ea72764), CS_Tree_BatchCull (55679a0547649d0b) and CS_Tree_BatchCull_ImposterOnly
// (89d08e561897d4e5), whose lane pairs flicker trees and objects at speed on NVIDIA (SHADDER
// v11.0 CULLED_AS_481, GPL-3.0-or-later).
&[
    (0x0c028454b58543f0, Rule::LanePairs), // CS_ShadowUnifiedClearRaster
    (0x191ecaed66eea3b1, Rule::LanePairs), // CS_ShadowRenderTiledCascades
    (0x2809db6c31de483d, Rule::LanePairs), // CS_GenerateRayBinOffsets
    (0x2889c21328c69e58, Rule::LanePairs),
    (0x5dc3b25986622949, Rule::LanePairs), // CS_TV_Tiled
    (0x9d1d228b02e56a96, Rule::LanePairs), // CS_GenerateRayBinOffsets
    (0xa64f464c720ebaed, Rule::LanePairs),
    (0xa929109552ce1e84, Rule::LanePairs),
    // CSVegetationPtFxOBBGpuSpawn. One console wave, with no group memory.
    (0xe75ab410050ae3e0, Rule::LanePairs),
    (0xf0c91b4d2578f5bf, Rule::LanePairs),
    (0xfd46520032208bed, Rule::LanePairs),
    (0x7168dd781ca7efb9, Rule::WaveWide), // CS_RayPrePass_Opaque_SSR
    (0xd2b169b82f67ec5b, Rule::WaveWide), // CS_RayPrePass_Alpha
    // Submerged volume transmission pass (8 x 8 x 1, one console wave per group): wave-wide
    // reductions and march-exit tests stay whole-wave while scalar-derived march bounds are
    // recomputed per half without LDS exchanges.
    (0x926c46bab3b86bd6, Rule::WaveWideMade),
    // ptfx_CS_PreRenderSprite. The rank and allocation use the whole wave.
    (0xc9da71da40af2e28, Rule::WaveWideMade),
    // CS_Emit_Static_Cylinder. Keep the lane-zero allocation and LDS guards.
    (0xdf3cf10a274e26ca, Rule::WaveWideMade),
]
