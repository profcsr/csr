// The entries of `by_hash::WATER_RESOLVE`: data only, read by the code there (which says what an
// entry means and the switch that leaves them out); not part of the translator's identity
// (`crate::sources`): each program's cache key takes what applies to it (`crate::emit::rules_for`).
//
// CS_TemporalResolve2_Water (9a33a94e28209a2f) with the water's reflections traced at the screen's
// resolution (`global_illumination_quality` ultra, which no console runs). At half resolution
// (`s75` = 1) every rule runs the title's code: the shift is 1, one group a tile, the history
// halved, the four stores. Sources (GPL-3.0-or-later, the words theirs, checked again here against
// this title's code): Nerr (larp-nerr f73e22b) via aqu1nex, VODKA #533 (skuza-oss/vodka 0.7.1); the
// history candidates by PoolBoyVI, VODKA #1285; as larp-more-better v0.8.1 (REA) and tequila
// (recompdev/tequila, main d2f9bf172d) carry them. The renderer runs the dispatch from the full-size
// record (`csr-pc` `render/water_record.rs`): the title fills only that one at full resolution.
&[
    // CS_TemporalResolve2_Water (9a33a94e28209a2f). Nerr/larp-nerr
    // f73e22b, via aqu1nex (VODKA #533). Full resolution dispatches
    // four groups per tile. Half resolution still doubles coordinates.
    Code {
        len: 78528,
        fnv: 0x50dd_1599_dd20_8467,
        from: 0x88,
        to: 0xe0,
        every_host: true,
        words: &[
            0x9007_814B, // s7 = s75 >> 1 (half: 0, full: 1)
            0x8F08_8107, // s8 = s7 << 1
            0x9006_080A, // s6 = group >> s8
            0x8111_C110, // s17 = s75 * s75 - 1
            0x8711_110A, // s17 = group & s17
            0x81E0_0781, // s96 = 1 - s7
        ],
    },
    Code {
        len: 78528,
        fnv: 0x50dd_1599_dd20_8467,
        from: 0x1d0,
        to: 0x1d8,
        every_host: true,
        words: &[
            0x3402_1660, // v1 = v11 << s96
            0x3400_1460, // v0 = v10 << s96
        ],
    },
    // PoolBoyVI, VODKA #1285. The nine history candidates are in-bounds
    // integer pixels (0x11e5c..0x11e88). The original multiplies both axes
    // by 0.5 even when equal widths (s[6:7], 0x1b8) skip reconstruction
    // of the previous frame's pixel at 0x11ea8..0x11f48. Convert first
    // and halve only on that reconstruction path. For nonnegative pixels
    // uint(p) >> 1 equals uint(p * 0.5). The last word is s_nop padding.
    Code {
        len: 78528,
        fnv: 0x50dd_1599_dd20_8467,
        from: 0x11e8c,
        to: 0x11ea8,
        every_host: true,
        words: &[
            0x87EA_067E, // s_and_b64 vcc, exec, s[6:7]
            0x7E1C_0F0E, // v_cvt_u32_f32 v14, v14
            0x7E1E_0F0F, // v_cvt_u32_f32 v15, v15
            0xBF87_002B, // s_cbranch_vccnz 0x11f48
            0x2C1C_1C81, // v_lshrrev_b32 v14, 1, v14
            0x2C1E_1E81, // v_lshrrev_b32 v15, 1, v15
        ],
    },
    // Both output formats join at the first store. The three following
    // stores at (+1,0), (0,+1), (+1,+1) belong only to a half-resolution
    // ray. At full resolution they race the lanes for those pixels, even
    // across tile boundaries. The first store is the lane's own pixel.
    // s96 still holds the shift above. Use the nop at 0x12f8c and the
    // waitcnt (a no-op in translation) to branch after that store. Leave
    // VCC for the next format choice at 0x12fa4 unchanged.
    Code {
        len: 78528,
        fnv: 0x50dd_1599_dd20_8467,
        from: 0x12f7c,
        to: 0x12f80,
        every_host: true,
        words: &[0xBF82_0003], // packed output joins at 0x12f8c
    },
    Code {
        len: 78528,
        fnv: 0x50dd_1599_dd20_8467,
        from: 0x12f8c,
        to: 0x12fa4,
        every_host: true,
        words: &[
            0x4A0C_0081, // v_add_nc_u32 v6, 1, v0
            0x87EA_087E, // s_and_b64 vcc, exec, s[8:9]
            0xBF06_8060, // s_cmp_eq_u32 s96, 0
            0xF020_1F08, // image_store at (v0, v1), originally 0x12f9c
            0x0000_0D00,
            0xBF85_008C, // s_cbranch_scc1 0x131d4 (s_endpgm)
        ],
    },
]
