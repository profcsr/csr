// The entries of `by_hash::SHADOW_ATLAS`: data only, read by the code there (which says what an
// entry means and the switch they go with, `LARP_SHADOW_ATLAS_LAYOUT`); not part of the
// translator's identity (`crate::sources`): each program's cache key takes what applies to it
// (`crate::emit::rules_for`).
//
// The two translated writers of the local RT shadows' atlas that store `round(63 sqrt(v))` with no
// class bits: in the layer's layout `value << 2 | class` (the layout and the reason: with
// `SHADOW_ATLAS_LAYOUT` in `by_hash.rs`). From larp-more-better v0.8.1 by REA and tequila (both
// after Vodka by skuza; GPL-3.0-or-later); the words are theirs, checked again against this title's
// code (`tests/shadow_atlas_on.rs`).
&[
    //
    // eb9a057a81d18c42, CS_TraceShadowRays_ScreenSpaceOnlyFullRes: it binds the atlas at table 1
    // +0x160 and its twin at +0x140 (`s_load_dwordx8` at 0x63f0 and 0x6344) and stores into both,
    // at 0x6404 and 0x6410, `v[5:8]`: v5 = `v_cvt_u32_f32` of `v_fma_f32 v5, 63.0, sqrt, 0.5`
    // (0x60d0-0x60ec), copied to v6..v8 (0x63b8-0x63d0) and not written in between. That is
    // `round(63 sqrt(v))` with class 0, the console's layout with no class bits; in the layer's it
    // is that value << 2. The stretch 0x60d8..0x60f0 makes room for the shift: of its two
    // `s_mov_b64 .., exec` (0x60d8 into s[36:37], 0x60dc into s[6:7]), which save the same exec,
    // the second goes, and its one read, `s_mov_b64 exec, s[6:7]` at 0x6318, reads s[36:37],
    // which nothing writes after 0x60d8 (its one other read is `s_bcnt1_i32_b64` at 0x61dc).
    // Every path to the stores runs 0x60d8..0x60f0, and nothing branches into it.
    Code {
        len: 29632,
        fnv: 0x40c3_10aa_bce1_82f4,
        from: 0x60d8,
        to: 0x60f0,
        every_host: true,
        words: &[
            0xBEA4_047E, // 60d8 s_mov_b64 s[36:37], exec (the title's)
            0xD54B_0005, // 60dc v_fma_f32 v5, 63.0, v5, 0.5 (the title's at 0x60e0)
            0x03C2_0AFF,
            0x427C_0000,
            0x7E0A_0F05, // 60e8 v_cvt_u32_f32 v5, v5 (0x60ec)
            0x340A_0A82, // 60ec v_lshlrev_b32 v5, 2, v5: the layer's layout, class 0
        ],
    },
    Code {
        len: 29632,
        fnv: 0x40c3_10aa_bce1_82f4,
        from: 0x6318,
        to: 0x631c,
        every_host: true,
        words: &[
            0xBEFE_0424, // 6318 s_mov_b64 exec, s[36:37] (s[6:7] in the title's code)
        ],
    },
    // e6ac855a4cddb16d, CS_TraceShadowRays_ScreenSpaceOnlyCheckerboard (it reads the atlas
    // nowhere). It stores two values into the atlas and its twin (table 1 +0x160 and +0x140, at
    // 0x70a8-0x70c4), one for each pixel of a checkerboard pair, chosen by `v_cndmask_b32` at
    // 0x7078 and 0x7084: the lane's own, v5 = `v_cvt_u32_f32` of `v_fma_f32 v9, 63.0, sqrt, 0.5`
    // (0x6ccc-0x6cec), class 0; and the other pixel's, v6 at 0x704c, either a neighbour's v5
    // (`quad_perm` copies at 0x6f5c, 0x6f64, 0x6f9c) or `min(class, 3) << 6 | value` made at
    // 0x6f94. The layer's layout takes both: v5 is shifted where it is made, so its copies are
    // too, and the store at 0x6f94 puts the value above the class. Room for the shift: the
    // title's three words there are `s_and_b32 s0, s80, exec_lo` (0x6cd4, 0x87007E50),
    // `s_mov_b32 s36, exec_lo` (0x6cd8, 0xBEA4037E) and `s_and_b32 s39, exec_lo, s0` (0x6cdc,
    // 0x8727007E). s0's reaching definition at 0x6cdc is the first of them (nothing between
    // writes s0, s80 or exec_lo), so s39 = exec_lo & (s80 & exec_lo) = s80 & exec_lo, and SCC,
    // which `s_and_b32` sets to s39 != 0 and `s_mov_b32` leaves, is the same. s0 is read nowhere
    // else before it is written again (0x6d4c on the path through 0x6cf8, 0x6f40 on the path
    // that branches to 0x6f1c; nothing branches into 0x6cd4..0x6cf0), so the two `s_and_b32`
    // become one, `s_and_b32 s39, s80, exec_lo`.
    Code {
        len: 32896,
        fnv: 0x342a_9848_c7dc_1377,
        from: 0x6cd4,
        to: 0x6cf0,
        every_host: true,
        words: &[
            0x8727_7E50, // 6cd4 s_and_b32 s39, s80, exec_lo (0x6cd4 and 0x6cdc)
            0xBEA4_037E, // 6cd8 s_mov_b32 s36, exec_lo (the title's)
            0xD54B_0009, // 6cdc v_fma_f32 v9, 63.0, v9, 0.5 (the title's at 0x6ce0)
            0x03C2_12FF,
            0x427C_0000,
            0x7E0A_0F09, // 6ce8 v_cvt_u32_f32 v5, v9 (0x6cec)
            0x340A_0A82, // 6cec v_lshlrev_b32 v5, 2, v5: the layer's layout, class 0
        ],
    },
    Code {
        len: 32896,
        fnv: 0x342a_9848_c7dc_1377,
        from: 0x6f94,
        to: 0x6f9c,
        every_host: true,
        words: &[
            0xD76F_0006, // 6f94 v_lshl_or_b32 v6, v6, 2, v7 (v6, v7, 6, v6)
            0x041D_0506,
        ],
    },
]
