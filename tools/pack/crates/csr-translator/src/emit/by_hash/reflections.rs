// The entries of `by_hash::REFLECTIONS`: data only, read by the code there (which says what an
// entry means and the switch that leaves them out); not part of the translator's identity
// (`crate::sources`): each program's cache key takes what applies to it (`crate::emit::rules_for`).
//
// The reflections traced at the screen's resolution (`global_illumination_quality` ultra, which no
// console runs): the temporal resolves' cache of texels in LDS widened, and the spatial filters'
// stores and tiles at full resolution. At the console's half resolution every rule here runs the
// title's code: the same texels at the same entries, one pass, the same stores (the tests in
// `by_hash/reflection_tests.rs` run the rules' words at both resolutions).
//
// Sources (all GPL-3.0-or-later, the words theirs, checked again here against this title's code):
// zeldapkmn, larpcity/larp #5225 (issue #1474); backported by MarkPorohnja in VODKA #902
// (skuza-oss/vodka); in larp-more-better v0.8.1 by REA (`crates/larp-shader/src/emit/by_hash/code.rs`);
// the three TemporalResolve1 siblings and the filters' gather and store rules from NEAT v0.2.0
// (clemthohere/NEAT-Xbox-compatibility-layer, 0a8b11c) as tequila (recompdev/tequila, main d2f9bf172d)
// has them.
&[
    // The reflections' temporal resolves, CS_TemporalResolve2_Opaque_FrameStatistics
    // (71883e40620a567a) and TemporalResolve1_Alpha (34992f2b65a789a5): the cache of reflection
    // texels a thread group keeps in LDS, made to hold what a group reads when the reflections
    // are traced at the screen's resolution (`global_illumination_quality` ultra). The console
    // runs both with the reflections at half resolution only, and its builds of them have the
    // cache that fits that.
    //
    // 71883e40620a567a. A group is 8 x 8 pixels, a quarter of a tile. `s46` is
    // `round(screen width / reflection width)` (0x168-0x198): 2 on the console, 1 at ultra. The
    // cache starts at texel `v8, v9 = (pixel & -8) / s46 - 2` (0x16c-0x25c): the group's texels
    // and two more on each side, for the neighbourhood a pixel filters. The fill (0x2a0-0x48c,
    // `for (i = thread; i < 64; i += 64)`: one pass) takes the texel at (x, y) = (i & 7, i >> 3)
    // from there and stores it as entry `x * 8 + y`: the colour's three dwords at
    // 260 + 12 * entry, the sample's position at 4 + 4 * entry. A pixel then reads the entry of
    // its own texel, `x, y = v12, v11 = texel - v8, v9` (0x624, 0x630; the read at 0x668-0x684,
    // made by every pixel when `s52 == s40`, 0x58c), and those of the texels up to two away
    // (0x6c4-0xc1c: `s12` = -2..2 on x, five reads on y), each as `(x << 3) + y`.
    //
    // At half resolution a group lies on 4 x 4 texels: x and y are 2..5, with the neighbours
    // 0..7, the 64 entries. At full resolution it lies on 8 x 8: x and y are 2..9, with the
    // neighbours 0..11. A pixel in the group's columns 6 and 7 then reads entries 66 and up,
    // which nothing wrote, as its own texel, and one in rows 6 and 7 reads
    // `(x + 1) * 8 + (y - 8)`, the texel a column on and eight rows up; a position read at
    // 4 + 4 * entry from entry 64 on is a colour's dword. On the screen: dark vertical lines and
    // fainter horizontal ones every 8 pixels of the render resolution, on every surface with
    // reflections (issue #1474).
    //
    // The layer's cache has 16 entries a column: entry `x * 16 + y`, with (x, y) =
    // (i & 15, i >> 4) for i below 192 (three passes: x 0..15, y 0..11), which holds the texels
    // either resolution reads, each at the (x, y) the console's code has it at. The colours stay
    // at 260 + 12 * entry (entries to 255: up to byte 3332) and the positions go behind them, at
    // 3332 + 4 * entry (up to 4356); `LDS_BYTES` gives both programs the 4,608 bytes that takes
    // (their headers allocate 1,536). The words changed are the fill's two that make (x, y), its
    // test, every `<< 3` that makes an entry of an x (not the `<< 3` of `entry * 12`, which
    // follows a `v_lshlrev_b32 .., 2, entry` each time), and the offset of every access to a
    // position; the stores and reads of colours, and LDS[0], are as they were.
    //
    // The fill's test, `v_cmpx_gt_u32 exec, 0xffffffc0, v7` (0x480), puts in EXEC the threads
    // that leave the loop (those whose index plus 64 does not wrap: all, after the first pass);
    // `v_cmpx_le_u32 exec, 128, v7` puts them there in the pass of index 128 + thread, so every
    // thread makes three passes. `v7` then holds that index, and is next written at 0x4a4 with
    // nothing reading it before. A group fills 192 entries where it filled 64, at half
    // resolution too, where it reads 64 of them.
    //
    // 34992f2b65a789a5: the same cache and layout, filled at 0x2c8-0x484 ((x, y) at 0x2d0 and
    // 0x2d4, the entry at 0x39c, the test at 0x478; `v6`, the index, is next written at 0x490).
    // Its texels are the reflection's (`s10`, 0x150-0x194, is the screen's width over the
    // reflection's), or every second one of them when LDS[0], a bit for each 2 x 2 block of the
    // group's pixels (0x110-0x138), has fewer than five bits set (`s30` = 2, 0x164-0x198). The
    // cache starts at `v1, v10 = (pixel & -8) / (s10 * s30) - 2` (0x19c-0x270), and a pixel's own
    // entry is at `x, y = v7, v8 = (texel >> (s30 - 1)) - v1, v10` (0x770-0x79c): 2..9 when
    // `s10 * s30` is 1. The reads: the pixel's own (0x8c8); three a pass of `s10` = -1..1 (0xa48,
    // 0xb6c, 0xc98: x and y up to two away); and those of the passes of `s14` and `s10` = -1..1
    // at 0xdc0-0x1340 (one or two away: `v26` and `v25` are a pass's two `x << 3`, 0xdd8 and
    // 0xddc, and the position's entry is made at 0x1008 and 0x12b8).
    //
    // 71883e40620a567a: the fill's (x, y).
    Code {
        len: 8512,
        fnv: 0x425f_4f8e_ab8c_7578,
        from: 0x2a8,
        to: 0x2b0,
        every_host: true,
        words: &[
            0x3616_0E8F, // 2a8 v_and_b32 v11, 15, v7 (7): x
            0x2C18_0E84, // 2ac v_lshrrev_b32 v12, 4, v7 (3): y
        ],
    },
    Code {
        len: 8512,
        fnv: 0x425f_4f8e_ab8c_7578,
        from: 0x3a8,
        to: 0x3b0,
        every_host: true,
        words: &[
            0xD746_000B, // 3a8 v_lshl_add_u32 v11, v11, 4, v12 (3): the entry written
            0x0431_090B,
        ],
    },
    // The position's store, and the fill's test: three passes.
    Code {
        len: 8512,
        fnv: 0x425f_4f8e_ab8c_7578,
        from: 0x478,
        to: 0x488,
        every_host: true,
        words: &[
            0xD834_0D04, // 478 ds_write_b32 v19, v12 offset:3332 (offset:4): the position
            0x0000_0C13,
            0x7DA6_0EFF, // 480 v_cmpx_le_u32 exec, 128, v7 (v_cmpx_gt_u32 exec, 0xffffffc0, v7)
            0x0000_0080,
        ],
    },
    // The reads.
    Code {
        len: 8512,
        fnv: 0x425f_4f8e_ab8c_7578,
        from: 0x668,
        to: 0x670,
        every_host: true,
        words: &[
            0xD746_0006, // 668 v_lshl_add_u32 v6, v12, 4, v11 (3): the pixel's own entry
            0x042D_090C,
        ],
    },
    Code {
        len: 8512,
        fnv: 0x425f_4f8e_ab8c_7578,
        from: 0x7e8,
        to: 0x7f0,
        every_host: true,
        words: &[
            0xD747_0027, // 7e8 v_add_lshl_u32 v39, s12, v12, 4 (3): the entries of column x + s12
            0x0212_180C,
        ],
    },
    Code {
        len: 8512,
        fnv: 0x425f_4f8e_ab8c_7578,
        from: 0x868,
        to: 0x870,
        every_host: true,
        words: &[
            0xD8D8_0D04, // 868 ds_read_b32 v43, v43 offset:3332 (offset:4)
            0x2B00_002B,
        ],
    },
    Code {
        len: 8512,
        fnv: 0x425f_4f8e_ab8c_7578,
        from: 0x938,
        to: 0x940,
        every_host: true,
        words: &[
            0xD8D8_0D04, // 938 ds_read_b32 v43, v43 offset:3332 (offset:4)
            0x2B00_002B,
        ],
    },
    Code {
        len: 8512,
        fnv: 0x425f_4f8e_ab8c_7578,
        from: 0xa08,
        to: 0xa10,
        every_host: true,
        words: &[
            0xD8D8_0D04, // a08 ds_read_b32 v43, v43 offset:3332 (offset:4)
            0x2B00_002B,
        ],
    },
    Code {
        len: 8512,
        fnv: 0x425f_4f8e_ab8c_7578,
        from: 0xad8,
        to: 0xae0,
        every_host: true,
        words: &[
            0xD8D8_0D04, // ad8 ds_read_b32 v43, v43 offset:3332 (offset:4)
            0x2B00_002B,
        ],
    },
    Code {
        len: 8512,
        fnv: 0x425f_4f8e_ab8c_7578,
        from: 0xba4,
        to: 0xbac,
        every_host: true,
        words: &[
            0xD8D8_0D04, // ba4 ds_read_b32 v42, v42 offset:3332 (offset:4)
            0x2A00_002A,
        ],
    },
    // 34992f2b65a789a5: the fill's (x, y).
    Code {
        len: 9728,
        fnv: 0x4a91_3b36_d8c4_f41d,
        from: 0x2d0,
        to: 0x2d8,
        every_host: true,
        words: &[
            0x361C_0C8F, // 2d0 v_and_b32 v14, 15, v6 (7): x
            0x2C1E_0C84, // 2d4 v_lshrrev_b32 v15, 4, v6 (3): y
        ],
    },
    Code {
        len: 9728,
        fnv: 0x4a91_3b36_d8c4_f41d,
        from: 0x39c,
        to: 0x3a4,
        every_host: true,
        words: &[
            0xD746_000E, // 39c v_lshl_add_u32 v14, v14, 4, v15 (3): the entry written
            0x043D_090E,
        ],
    },
    // The position's store, and the fill's test: three passes.
    Code {
        len: 9728,
        fnv: 0x4a91_3b36_d8c4_f41d,
        from: 0x470,
        to: 0x480,
        every_host: true,
        words: &[
            0xD834_0D04, // 470 ds_write_b32 v21, v15 offset:3332 (offset:4): the position
            0x0000_0F15,
            0x7DA6_0CFF, // 478 v_cmpx_le_u32 exec, 128, v6 (v_cmpx_gt_u32 exec, 0xffffffc0, v6)
            0x0000_0080,
        ],
    },
    // The reads.
    Code {
        len: 9728,
        fnv: 0x4a91_3b36_d8c4_f41d,
        from: 0x8c8,
        to: 0x8d0,
        every_host: true,
        words: &[
            0xD746_0009, // 8c8 v_lshl_add_u32 v9, v7, 4, v8 (3): the pixel's own entry
            0x0421_0907,
        ],
    },
    Code {
        len: 9728,
        fnv: 0x4a91_3b36_d8c4_f41d,
        from: 0xa48,
        to: 0xa50,
        every_host: true,
        words: &[
            0xD747_001B, // a48 v_add_lshl_u32 v27, v27, v7, 4 (3)
            0x0212_0F1B,
        ],
    },
    Code {
        len: 9728,
        fnv: 0x4a91_3b36_d8c4_f41d,
        from: 0xab0,
        to: 0xab8,
        every_host: true,
        words: &[
            0xD8D8_0D04, // ab0 ds_read_b32 v30, v30 offset:3332 (offset:4)
            0x1E00_001E,
        ],
    },
    Code {
        len: 9728,
        fnv: 0x4a91_3b36_d8c4_f41d,
        from: 0xb6c,
        to: 0xb74,
        every_host: true,
        words: &[
            0xD746_001E, // b6c v_lshl_add_u32 v30, v27, 4, v8 (3)
            0x0421_091B,
        ],
    },
    Code {
        len: 9728,
        fnv: 0x4a91_3b36_d8c4_f41d,
        from: 0xbd0,
        to: 0xbd8,
        every_host: true,
        words: &[
            0xD8D8_0D04, // bd0 ds_read_b32 v30, v30 offset:3332 (offset:4)
            0x1E00_001E,
        ],
    },
    Code {
        len: 9728,
        fnv: 0x4a91_3b36_d8c4_f41d,
        from: 0xc98,
        to: 0xca0,
        every_host: true,
        words: &[
            0xD747_001C, // c98 v_add_lshl_u32 v28, v28, v7, 4 (3)
            0x0212_0F1C,
        ],
    },
    Code {
        len: 9728,
        fnv: 0x4a91_3b36_d8c4_f41d,
        from: 0xd00,
        to: 0xd08,
        every_host: true,
        words: &[
            0xD8D8_0D04, // d00 ds_read_b32 v30, v30 offset:3332 (offset:4)
            0x1E00_001E,
        ],
    },
    Code {
        len: 9728,
        fnv: 0x4a91_3b36_d8c4_f41d,
        from: 0xdd8,
        to: 0xde0,
        every_host: true,
        words: &[
            0x3434_2E84, // dd8 v_lshlrev_b32 v26, 4, v23 (3): column x + s14
            0x3432_3084, // ddc v_lshlrev_b32 v25, 4, v24 (3): column x + 2 * s14
        ],
    },
    Code {
        len: 9728,
        fnv: 0x4a91_3b36_d8c4_f41d,
        from: 0x1008,
        to: 0x100c,
        every_host: true,
        words: &[
            0x343E_3E84, // 1008 v_lshlrev_b32 v31, 4, v31 (3): the column of the position read
        ],
    },
    Code {
        len: 9728,
        fnv: 0x4a91_3b36_d8c4_f41d,
        from: 0x1020,
        to: 0x1028,
        every_host: true,
        words: &[
            0xD8D8_0D04, // 1020 ds_read_b32 v27, v27 offset:3332 (offset:4)
            0x1B00_001B,
        ],
    },
    Code {
        len: 9728,
        fnv: 0x4a91_3b36_d8c4_f41d,
        from: 0x12b8,
        to: 0x12bc,
        every_host: true,
        words: &[
            0x343E_3E84, // 12b8 v_lshlrev_b32 v31, 4, v31 (3): the same in the pass's second half
        ],
    },
    Code {
        len: 9728,
        fnv: 0x4a91_3b36_d8c4_f41d,
        from: 0x12d0,
        to: 0x12d8,
        every_host: true,
        words: &[
            0xD8D8_0D04, // 12d0 ds_read_b32 v27, v27 offset:3332 (offset:4)
            0x1B00_001B,
        ],
    },
    // The three TemporalResolve1 siblings below and the SpatialFilter full-resolution gather /
    // store rules after them: adapted from NEAT v0.2.0
    // (clemthohere/NEAT-Xbox-compatibility-layer, 0a8b11c), GPL-3.0-or-later, as tequila has
    // them. Each replaced word differs from the title's only where the comments say (constants,
    // LDS offsets, the fill loop's bound; `tests/reflections_full_res.rs` reads the title's
    // instructions at every stretch), and the fill index is written again after its loop
    // (0x424 / 0x414 / 0x3a4) before any read.
    // 0ffd3b911e35e7d0 (CS_TemporalResolve1_Opaque_FrameStatistics): same 8x8 -> 16x12 LDS
    // cache widening as 71883e40620a567a. Colours at 260 + 12*entry (LDS[0] at 0), positions
    // moved from offset:4 to offset:3332. Fill index `v1` is overwritten at 0x424 (image_load)
    // before any read after the loop.
    Code {
        len: 8512,
        fnv: 0x7e3c_ed6b_269c_dc97,
        from: 0x230,
        to: 0x238,
        every_host: true,
        words: &[
            0x3616_028F, // 230 v_and_b32 v11, 15, v1 (7): x
            0x2C18_0284, // 234 v_lshrrev_b32 v12, 4, v1 (3): y
        ],
    },
    Code {
        len: 8512,
        fnv: 0x7e3c_ed6b_269c_dc97,
        from: 0x330,
        to: 0x338,
        every_host: true,
        words: &[
            0xD746_000B, // 330 v_lshl_add_u32 v11, v11, 4, v12 (3): the entry written
            0x0431_090B,
        ],
    },
    Code {
        len: 8512,
        fnv: 0x7e3c_ed6b_269c_dc97,
        from: 0x400,
        to: 0x410,
        every_host: true,
        words: &[
            0xD834_0D04, // 400 ds_write_b32 v19, v12 offset:3332 (offset:4): the position
            0x0000_0C13,
            0x7DA6_02FF, // 408 v_cmpx_le_u32 exec, 128, v1 (v_cmpx_gt_u32 exec, 0xffffffc0, v1)
            0x0000_0080,
        ],
    },
    Code {
        len: 8512,
        fnv: 0x7e3c_ed6b_269c_dc97,
        from: 0x5a0,
        to: 0x5a8,
        every_host: true,
        words: &[
            0xD746_0001, // 5a0 v_lshl_add_u32 v1, v12, 4, v13 (3): the pixel's own entry
            0x0435_090C,
        ],
    },
    Code {
        len: 8512,
        fnv: 0x7e3c_ed6b_269c_dc97,
        from: 0x710,
        to: 0x718,
        every_host: true,
        words: &[
            0xD747_0019, // 710 v_add_lshl_u32 v25, s7, v12, 4 (3): column x + s7
            0x0212_1807,
        ],
    },
    Code {
        len: 8512,
        fnv: 0x7e3c_ed6b_269c_dc97,
        from: 0x770,
        to: 0x778,
        every_host: true,
        words: &[
            0xD8D8_0D04, // 770 ds_read_b32 v30, v30 offset:3332 (offset:4)
            0x1E00_001E,
        ],
    },
    Code {
        len: 8512,
        fnv: 0x7e3c_ed6b_269c_dc97,
        from: 0x840,
        to: 0x848,
        every_host: true,
        words: &[
            0xD8D8_0D04, // 840 ds_read_b32 v30, v30 offset:3332 (offset:4)
            0x1E00_001E,
        ],
    },
    Code {
        len: 8512,
        fnv: 0x7e3c_ed6b_269c_dc97,
        from: 0x910,
        to: 0x918,
        every_host: true,
        words: &[
            0xD8D8_0D04, // 910 ds_read_b32 v30, v30 offset:3332 (offset:4)
            0x1E00_001E,
        ],
    },
    Code {
        len: 8512,
        fnv: 0x7e3c_ed6b_269c_dc97,
        from: 0x9e0,
        to: 0x9e8,
        every_host: true,
        words: &[
            0xD8D8_0D04, // 9e0 ds_read_b32 v30, v30 offset:3332 (offset:4)
            0x1E00_001E,
        ],
    },
    Code {
        len: 8512,
        fnv: 0x7e3c_ed6b_269c_dc97,
        from: 0xab0,
        to: 0xab8,
        every_host: true,
        words: &[
            0xD8D8_0D04, // ab0 ds_read_b32 v32, v32 offset:3332 (offset:4)
            0x2000_0020,
        ],
    },
    // 6547aeeef562cc81 (CS_TemporalResolve1_Opaque): same 8x8 -> 16x12 LDS cache widening.
    // No LDS[0] stats word: colours at 256 + 12*entry (up to 3328), positions moved from
    // offset:0 to offset:3332 (up to 4356 <= 4608). Fill index `v8` is overwritten at 0x414.
    Code {
        len: 7168,
        fnv: 0x1b47_fc62_14f0_1eab,
        from: 0x220,
        to: 0x228,
        every_host: true,
        words: &[
            0x3616_108F, // 220 v_and_b32 v11, 15, v8 (7): x
            0x2C18_1084, // 224 v_lshrrev_b32 v12, 4, v8 (3): y
        ],
    },
    Code {
        len: 7168,
        fnv: 0x1b47_fc62_14f0_1eab,
        from: 0x320,
        to: 0x328,
        every_host: true,
        words: &[
            0xD746_000B, // 320 v_lshl_add_u32 v11, v11, 4, v12 (3): the entry written
            0x0431_090B,
        ],
    },
    Code {
        len: 7168,
        fnv: 0x1b47_fc62_14f0_1eab,
        from: 0x3f0,
        to: 0x400,
        every_host: true,
        words: &[
            0xD834_0D04, // 3f0 ds_write_b32 v19, v12 offset:3332 (offset:0): the position
            0x0000_0C13,
            0x7DA6_10FF, // 3f8 v_cmpx_le_u32 exec, 128, v8 (v_cmpx_gt_u32 exec, 0xffffffc0, v8)
            0x0000_0080,
        ],
    },
    Code {
        len: 7168,
        fnv: 0x1b47_fc62_14f0_1eab,
        from: 0x594,
        to: 0x59c,
        every_host: true,
        words: &[
            0xD746_0008, // 594 v_lshl_add_u32 v8, v6, 4, v7 (3): the pixel's own entry
            0x041D_0906,
        ],
    },
    Code {
        len: 7168,
        fnv: 0x1b47_fc62_14f0_1eab,
        from: 0x700,
        to: 0x708,
        every_host: true,
        words: &[
            0xD747_001D, // 700 v_add_lshl_u32 v29, s7, v6, 4 (3): column x + s7
            0x0212_0C07,
        ],
    },
    Code {
        len: 7168,
        fnv: 0x1b47_fc62_14f0_1eab,
        from: 0x760,
        to: 0x768,
        every_host: true,
        words: &[
            0xD8D8_0D04, // 760 ds_read_b32 v33, v33 offset:3332 (offset:0)
            0x2100_0021,
        ],
    },
    Code {
        len: 7168,
        fnv: 0x1b47_fc62_14f0_1eab,
        from: 0x830,
        to: 0x838,
        every_host: true,
        words: &[
            0xD8D8_0D04, // 830 ds_read_b32 v33, v33 offset:3332 (offset:0)
            0x2100_0021,
        ],
    },
    Code {
        len: 7168,
        fnv: 0x1b47_fc62_14f0_1eab,
        from: 0x900,
        to: 0x908,
        every_host: true,
        words: &[
            0xD8D8_0D04, // 900 ds_read_b32 v33, v33 offset:3332 (offset:0)
            0x2100_0021,
        ],
    },
    Code {
        len: 7168,
        fnv: 0x1b47_fc62_14f0_1eab,
        from: 0x9d0,
        to: 0x9d8,
        every_host: true,
        words: &[
            0xD8D8_0D04, // 9d0 ds_read_b32 v33, v33 offset:3332 (offset:0)
            0x2100_0021,
        ],
    },
    Code {
        len: 7168,
        fnv: 0x1b47_fc62_14f0_1eab,
        from: 0xaa0,
        to: 0xaa8,
        every_host: true,
        words: &[
            0xD8D8_0D04, // aa0 ds_read_b32 v32, v32 offset:3332 (offset:0)
            0x2000_0020,
        ],
    },
    // cdaa46da629ca631 (CS_TemporalResolve1_Water): same 8x8 -> 16x12 LDS cache widening.
    // Colours at 256 + 12*entry, positions moved from offset:0 to offset:3332. Its 3x3 filter
    // loop (`s7` = -1..1) is unrolled 2x along X (column shifts at 0x838 and 0xad0, three
    // position reads per X half = 6 reads). Fill index `v9` is overwritten at 0x3a4.
    Code {
        len: 6272,
        fnv: 0x9182_a516_b505_e2ab,
        from: 0x210,
        to: 0x218,
        every_host: true,
        words: &[
            0x3618_128F, // 210 v_and_b32 v12, 15, v9 (7): x
            0x2C1A_1284, // 214 v_lshrrev_b32 v13, 4, v9 (3): y
        ],
    },
    Code {
        len: 6272,
        fnv: 0x9182_a516_b505_e2ab,
        from: 0x2b4,
        to: 0x2bc,
        every_host: true,
        words: &[
            0xD746_000C, // 2b4 v_lshl_add_u32 v12, v12, 4, v13 (3): the entry written
            0x0435_090C,
        ],
    },
    Code {
        len: 6272,
        fnv: 0x9182_a516_b505_e2ab,
        from: 0x388,
        to: 0x398,
        every_host: true,
        words: &[
            0xD834_0D04, // 388 ds_write_b32 v19, v13 offset:3332 (offset:0): the position
            0x0000_0D13,
            0x7DA6_12FF, // 390 v_cmpx_le_u32 exec, 128, v9 (v_cmpx_gt_u32 exec, 0xffffffc0, v9)
            0x0000_0080,
        ],
    },
    Code {
        len: 6272,
        fnv: 0x9182_a516_b505_e2ab,
        from: 0x688,
        to: 0x690,
        every_host: true,
        words: &[
            0xD746_0006, // 688 v_lshl_add_u32 v6, v8, 4, v9 (3): the pixel's own entry
            0x0425_0908,
        ],
    },
    Code {
        len: 6272,
        fnv: 0x9182_a516_b505_e2ab,
        from: 0x838,
        to: 0x840,
        every_host: true,
        words: &[
            0xD747_001D, // 838 v_add_lshl_u32 v29, s7, v8, 4 (3): first unrolled X column
            0x0212_1007,
        ],
    },
    Code {
        len: 6272,
        fnv: 0x9182_a516_b505_e2ab,
        from: 0x8a0,
        to: 0x8a8,
        every_host: true,
        words: &[
            0xD8D8_0D04, // 8a0 ds_read_b32 v33, v33 offset:3332 (offset:0)
            0x2100_0021,
        ],
    },
    Code {
        len: 6272,
        fnv: 0x9182_a516_b505_e2ab,
        from: 0x978,
        to: 0x980,
        every_host: true,
        words: &[
            0xD8D8_0D04, // 978 ds_read_b32 v33, v33 offset:3332 (offset:0)
            0x2100_0021,
        ],
    },
    Code {
        len: 6272,
        fnv: 0x9182_a516_b505_e2ab,
        from: 0xa50,
        to: 0xa58,
        every_host: true,
        words: &[
            0xD8D8_0D04, // a50 ds_read_b32 v32, v32 offset:3332 (offset:0)
            0x2000_0020,
        ],
    },
    Code {
        len: 6272,
        fnv: 0x9182_a516_b505_e2ab,
        from: 0xad0,
        to: 0xad8,
        every_host: true,
        words: &[
            0xD747_001D, // ad0 v_add_lshl_u32 v29, s7, v8, 4 (3): second unrolled X column
            0x0212_1007,
        ],
    },
    Code {
        len: 6272,
        fnv: 0x9182_a516_b505_e2ab,
        from: 0xb38,
        to: 0xb40,
        every_host: true,
        words: &[
            0xD8D8_0D04, // b38 ds_read_b32 v33, v33 offset:3332 (offset:0)
            0x2100_0021,
        ],
    },
    Code {
        len: 6272,
        fnv: 0x9182_a516_b505_e2ab,
        from: 0xc10,
        to: 0xc18,
        every_host: true,
        words: &[
            0xD8D8_0D04, // c10 ds_read_b32 v33, v33 offset:3332 (offset:0)
            0x2100_0021,
        ],
    },
    Code {
        len: 6272,
        fnv: 0x9182_a516_b505_e2ab,
        from: 0xce8,
        to: 0xcf0,
        every_host: true,
        words: &[
            0xD8D8_0D04, // ce8 ds_read_b32 v32, v32 offset:3332 (offset:0)
            0x2000_0020,
        ],
    },
    // The reflections' spatial filters, SpatialFilter_Std (63381c3250b287fa) and SpatialFilter
    // (ff6fdf23ce0b9048): where they store a texel's filtered colour when the reflections are
    // traced at the screen's resolution (`global_illumination_quality` ultra), which the console
    // does not do. The two builds have the same head and the same end; the offsets are
    // SpatialFilter_Std's, with SpatialFilter's in brackets.
    //
    // A thread is one reflection texel, `v0, v1` (0x118, 0x124), of a group of 8 x 8: one group
    // for a 16 x 16 tile of the screen at half resolution and, as these builds read the group's
    // number, four at full (`s6` = 1 or 2, 0x50-0x60, from the reflection's width against the
    // screen's; the number is taken apart with it, 0x64-0x124. The tiles the title runs them
    // for at full resolution are another rule's, below). The filter stores two things:
    // - at the texel, `v0, v1`, its hit distance and hit vector (0x14d4 [0x3764]);
    // - at the screen's pixels, its colour (0x13a4-0x14b4 [0x3634-0x3744]): it gathers a word
    //   of each of four pixels at `(v0 + 0.5, v1 + 0.5) / reflection size` (0x23c-0x264), at
    //   half resolution the texel's 2 x 2 pixels, and stores the colour at each of them whose
    //   word is set without its bit 2: at `(2 * v0 + i, 2 * v1 + j)`.
    // CS_TemporalResolve2_Opaque_FrameStatistics (71883e40620a567a, above) loads both: the hit
    // distance and vector at a pixel's texel, `pixel / s46` (its 0x55c), and a texel's colour
    // at `texel * s46 + the texel's sample offset` (its 0x2dc-0x390), which at half resolution
    // is the pixel of the texel's four that was traced. (That the resolve's two are the
    // filter's two is read from what the chain's programs store and load, not from the title's
    // tables of views, which no shader holds: before the resolve, the filters alone store a
    // colour by the screen's pixels; every other store of the opaque reflections' programs is
    // by texels.)
    //
    // At full resolution `s46` is 1, a texel is a pixel, and the resolve loads texel (x, y)'s
    // colour at (x, y), while these builds still store it at `(2 * x + i, 2 * y + j)`. The
    // resolve then takes, for pixel (x, y), the colour filtered for texel (x / 2, y / 2), or,
    // where nothing stored one this frame, what an earlier frame left there. The hit distance
    // and vector it takes are the pixel's own.
    //
    // The rule: `s90`, which neither build writes or reads, is `2 - s6`, 1 at half resolution
    // and 0 at full. It is made where a `s_waitcnt` was (0xcc: after `s6` is read from its
    // lane, 0x60, and before 1 is taken from it, 0xfc; SCC, which `s_sub_i32` sets, is next
    // written at 0xd4 with nothing reading it before; the first branch is at 0x144).
    //
    // At half resolution (`s90` = 1, `s6` = 1), all four stores run as in the title's code:
    // `(2 * v0 + i, 2 * v1 + j)` gated by each of the four `image_gather4_lz` channels.
    // At full resolution (`s90` = 0, `s6` = 2), running all four stores at `(v0, v1)` bleeds
    // filtered colour onto non-reflective pixels adjacent to reflective ones whenever any of
    // the three neighbour channels is set. To gate strictly on the thread's own pixel `(v0, v1)`:
    // - `s97, s98` (unused SGPRs, computed at 0x98..0xb4 in the pass-setup slack) hold
    //   `0.5 * inv_w, 0.5 * inv_h` (IEEE exponent - 1: `s58/s59 [s70/s71] - 0x00800000`) when
    //   `s6 == 2`, and `0` when `s6 == 1`.
    // - At 0x254 [0x260], `v_fma_f32 v2, inv_w, v7, s97` / `v_fma_f32 v3, inv_h, v8, s98`
    //   keeps `v7, v8` (`v0 + 0.5, v1 + 0.5`, live across the filter kernel) untouched while
    //   biasing the gather4 UV by `+0.5` texel at full resolution (`(v0 + 1.0) / W`). That puts
    //   the gather4 bilinear footprint dead center at `t = v0 + 0.5` (0.5 texel margin on every
    //   resolution, clamp-safe at `v0 = W - 1`), guaranteeing channel `w` (`v5`, Store 4) is
    //   unambiguously the thread's own pixel `(v0, v1)`. At half resolution `s97 = s98 = 0`,
    //   so the UV is bit-identical to the title's code.
    // - At 0x13ac [0x363c], the hit-vector `v15` calculation (originally interleaved with Store
    //   1's condition) completes first; then `s_cmp_eq_u32 s90, 0; s_cbranch_scc1 0x1488 [0x3718]`
    //   skips the three neighbour stores at full resolution and runs only Store 4 (whose coords
    //   `v << s90` at 0x14a4 [0x3734] write `(v0, v1)` when `s90 == 0` and `(2*v0, 2*v1)` when
    //   `s90 == 1`). At half resolution Stores 1..3 keep the title's original `1` shifts.
    //
    // In the title's code (tequila checked it, and the test above reads it): s58/s59 [s70/s71] come from the
    // `s_buffer_load_dwordx4` at 0x3c, waited at 0x4c, on every pass (the pass loop re-enters
    // at 0x28); neither build reads or writes s96-s99; the original 0x254 [0x260] block is
    // `v_mul_f32 v2, s58, v7`, `v_mul_f32 v3, s59, v8`, `s_mov_b32 s3, 0`, two `s_waitcnt`s and
    // the gather (the waits mean nothing to the translation); Store 4 at 0x1488 [0x3718] makes
    // its own EXEC mask from the full EXEC, and after it only `image_store v[15:18]` at
    // `(v0, v1)` runs, so skipping Stores 1..3 leaves nothing unset (VCC and SCC are rewritten
    // before any read).
    //
    // 63381c3250b287fa: `s90`, gather4 UV FMA, full-res neighbour-store skip, and Store 4 shift.
    Code {
        len: 5504,
        fnv: 0x5760_82ff_a6c8_171c,
        from: 0xcc,
        to: 0xd0,
        every_host: true,
        words: &[
            0x81DA_0682, // cc s_sub_i32 s90, 2, s6 (s_waitcnt vmcnt(0))
        ],
    },
    Code {
        len: 5504,
        fnv: 0x5760_82ff_a6c8_171c,
        from: 0x254,
        to: 0x270,
        every_host: true,
        words: &[
            0xD54B_0002, // 254 v_fma_f32 v2, s58, v7, s97
            0x0186_0E3A,
            0xD54B_0003, // 25c v_fma_f32 v3, s59, v8, s98
            0x018A_103B,
            0xBE83_0380, // 264 s_mov_b32 s3, 0
            0xF11C_0208, // 268 image_gather4_lz v[2:5], v[2:3], s[8:15], s[0:3] dmask:0x2 dim:SQ_RSRC_IMG_2D
            0x0002_0202,
        ],
    },
    // Reorder `v15` before the full-res skip branch so `v15` is computed on both paths.
    Code {
        len: 5504,
        fnv: 0x5760_82ff_a6c8_171c,
        from: 0x13ac,
        to: 0x13bc,
        every_host: true,
        words: &[
            0x7D8A_0E80, // 13ac v_cmp_ne_u32 vcc, 0, v7
            0xD501_000A, // 13b0 v_cndmask_b32 v10, 1.0, -1.0, vcc
            0x01A9_E6F2,
            0x0E1E_1517, // 13b8 v_mul_legacy_f32 v15, v23, v10
        ],
    },
    // Skip neighbour stores 1..3 at full resolution (`s90 == 0`); at half resolution run Store 1
    // with the exact same `exec & (v2 != 0) & ((v2 & 4) == 0)` mask via VOPC32 `v_cmpx`.
    Code {
        len: 5504,
        fnv: 0x5760_82ff_a6c8_171c,
        from: 0x13bc,
        to: 0x13d4,
        every_host: true,
        words: &[
            0xBF06_805A, // 13bc s_cmp_eq_u32 s90, 0
            0xBF85_0031, // 13c0 s_cbranch_scc1 0x1488 (Store 4, own pixel v5)
            0x3610_0484, // 13c4 v_and_b32 v8, 4, v2
            0xBE80_047E, // 13c8 s_mov_b64 s[0:1], exec
            0x7DAA_0480, // 13cc v_cmpx_ne_u32 exec, 0, v2
            0x7DA4_1080, // 13d0 v_cmpx_eq_u32 exec, 0, v8
        ],
    },
    // Store 4 (own pixel `(0, 0)` from `v5`): `(v0 << s90, v1 << s90)`.
    Code {
        len: 5504,
        fnv: 0x5760_82ff_a6c8_171c,
        from: 0x14a4,
        to: 0x14ac,
        every_host: true,
        words: &[
            0x3406_025A, // 14a4 v_lshlrev_b32 v3, s90, v1 (1)
            0x3404_005A, // 14a8 v_lshlrev_b32 v2, s90, v0 (1)
        ],
    },
    // ff6fdf23ce0b9048: the same.
    Code {
        len: 14336,
        fnv: 0x0af3_8db4_05c5_9ec3,
        from: 0xcc,
        to: 0xd0,
        every_host: true,
        words: &[
            0x81DA_0682, // cc s_sub_i32 s90, 2, s6 (s_waitcnt vmcnt(0))
        ],
    },
    Code {
        len: 14336,
        fnv: 0x0af3_8db4_05c5_9ec3,
        from: 0x260,
        to: 0x27c,
        every_host: true,
        words: &[
            0xD54B_0002, // 260 v_fma_f32 v2, s70, v7, s97
            0x0186_0E46,
            0xD54B_0003, // 268 v_fma_f32 v3, s71, v8, s98
            0x018A_1047,
            0xBE83_0380, // 270 s_mov_b32 s3, 0
            0xF11C_0208, // 274 image_gather4_lz v[2:5], v[2:3], s[8:15], s[0:3] dmask:0x2 dim:SQ_RSRC_IMG_2D
            0x0002_0202,
        ],
    },
    Code {
        len: 14336,
        fnv: 0x0af3_8db4_05c5_9ec3,
        from: 0x363c,
        to: 0x364c,
        every_host: true,
        words: &[
            0x7D8A_1480, // 363c v_cmp_ne_u32 vcc, 0, v10
            0xD501_000A, // 3640 v_cndmask_b32 v10, 1.0, -1.0, vcc
            0x01A9_E6F2,
            0x0E1E_1513, // 3648 v_mul_legacy_f32 v15, v19, v10
        ],
    },
    Code {
        len: 14336,
        fnv: 0x0af3_8db4_05c5_9ec3,
        from: 0x364c,
        to: 0x3664,
        every_host: true,
        words: &[
            0xBF06_805A, // 364c s_cmp_eq_u32 s90, 0
            0xBF85_0031, // 3650 s_cbranch_scc1 0x3718 (Store 4, own pixel v5)
            0x3616_0484, // 3654 v_and_b32 v11, 4, v2
            0xBE80_047E, // 3658 s_mov_b64 s[0:1], exec
            0x7DAA_0480, // 365c v_cmpx_ne_u32 exec, 0, v2
            0x7DA4_1680, // 3660 v_cmpx_eq_u32 exec, 0, v11
        ],
    },
    Code {
        len: 14336,
        fnv: 0x0af3_8db4_05c5_9ec3,
        from: 0x3734,
        to: 0x373c,
        every_host: true,
        words: &[
            0x3406_025A, // 3734 v_lshlrev_b32 v3, s90, v1 (1)
            0x3404_005A, // 3738 v_lshlrev_b32 v2, s90, v0 (1)
        ],
    },
    // The same two filters: the tiles they are run for when the reflections are traced at the
    // screen's resolution. (Offsets as above: SpatialFilter_Std's, SpatialFilter's in brackets.)
    //
    // CS_Tiling_Generate_Opaque (2cc4c197ee29e291) lists the 16 x 16 tiles of the screen that
    // hold a pixel with reflections, in two forms: a tile's corner in pixels over two, counted
    // once a tile, and its corner in pixels, counted four times a tile. It makes them for the
    // passes that take every tile (its table +0x100 and +0x160, counted at +0x80 +64 and +0:
    // 0x4fc-0x6d0, the first only at half resolution, 0x520-0x52c) and, at either resolution,
    // for each of the tiles' two kinds (LDS[0], 0x474-0x488; 0x73c-0x858: the lists at +0x120
    // and +0x60, counted at +0x140 +0 and +32, and those at +0xa0 and +0xe0, counted at +64 and
    // +96). A pass that goes by tiles takes a tile's corner from its list as its texels' and
    // its group's number as `tile * s6 * s6 + the group in the tile` (here 0x64-0x124): the
    // first form fits it at half resolution, the second at full.
    //
    // The list and the count are the title's to give. At full resolution it gives every other
    // such pass of the reflections the second form, and these two the first, as at half. (A
    // diagnostics capture of a frame at `global_illumination_quality` high and of one at ultra,
    // 2656 x 1104, names each pass's views and the address of its dispatch's arguments. At
    // ultra the prepass, the budget, the ray bins and the resolve have the tiling's +0x160 list
    // and the count at +0x80 +0, the shader bins the count at +32, the alpha chain's passes
    // their tiling's likewise; SpatialFilter_Std and SpatialFilter have the lists at +0x120 and
    // +0x60 and the counts at +0x140 +0 and +32, at ultra as at high. No pass has the lists at
    // +0xa0 and +0xe0.) At full resolution a filter then runs a quarter of the groups its
    // tiles take, for the first quarter of its list, and a group filters 8 x 8 texels of the
    // 16 x 16 at half of its tile's place. A texel with reflections has its colour stored in
    // a frame that lists, in that quarter, a tile at twice the texel's place, and keeps an
    // earlier frame's in every other: no other program stores the colour of a pixel with
    // reflections (34fb51b8a0312e82, before the filters, stores that of a pixel without, its
    // 0x11ec-0x1750: by bit 2 of the word the filters gather). The texels of the screen's
    // right and lower halves are never filtered. On the screen: a reflection stays as it was
    // until something with reflections is at twice its place.
    //
    // The rule: a group is one tile at either resolution, as the title lists and counts them,
    // and at full resolution a thread filters four texels, one of each 8 x 8 of the tile, in
    // four passes of the program. Registers neither build names hold what a pass needs of the
    // one before: `s91` the pass; `s92` the group's number (`s10`, which the title's head
    // also uses as scratch, 0x9c, and the body loads over, 0x148); `s93` the passes,
    // `s6 * s6`; `s[94:95]` EXEC as the program is entered; `s96` the title's `s4` (`s5` is 0
    // from the head on, and the body loads over both).
    // - 0x0-0x18: the head's three moves (the title's 0x1c-0x24), then those registers. (The 28
    //   bytes before 0x1c were two `v_nop` of three words and an `s_inst_prefetch`.)
    // - 0x28-0x60, the title's, starts a pass: the constants, and `s6`.
    // - 0x64-0x6c: `s93`; the tile, `s9`, is the group's number. (The title's division of the
    //   number by `s6 * s6`, 0x64-0xbc, is gone; at half resolution its quotient was the number.)
    // - 0x70-0x94, jumped over on the way in and reached from the program's two ends (0x29c
    //   [0x2a8], where no pixel of the group's texels has reflections, and 0x14dc [0x376c]:
    //   each an `s_endpgm` in the title's code): the next pass, or the end. For a pass EXEC is
    //   the entry's again, `v0, v1` are the thread's place in its group again (`& 7`, with
    //   EXEC restored first: they hold the texel from 0x118 and 0x124, nothing else writes
    //   them, and a group's first texel is a multiple of 8 on both axes) and `s4, s5` are
    //   the head's.
    // - 0xf0-0xfc: the group in the tile, `s0`, is the pass, where the title had the
    //   division's remainder, and the tile's corner, `s3, s2`, is shifted left by `s6 - 1`
    //   (the title's `s6 - 1`, moved up from 0xfc): by 1 at full resolution, to texels.
    // At half resolution `s93` is 1 and the shift 0: one pass, the title's code. A pass reads
    // nothing an earlier one wrote but the registers above and the table's address, `s[64:65]`
    // [`s[76:77]`], which only the head writes: the title's code, one pass, reads no register
    // it has not written but its inputs (`s4`, `s5`, `s10`, `v0`, `v1`), and the two reads of
    // a lane's value for the wave (0x60, 0xd0) are of values every lane and every pass has
    // alike. With the list in the second form and its count the rule would be wrong: the
    // title gives these two programs that at neither setting.
    //
    // 63381c3250b287fa.
    Code {
        len: 5504,
        fnv: 0x5760_82ff_a6c8_171c,
        from: 0x0,
        to: 0x28,
        every_host: true,
        words: &[
            0xBEC0_0305, // 0 s_mov_b32 s64, s5 (the title's 0x1c)
            0xBE85_0380, // 4 s_mov_b32 s5, 0 (0x20)
            0xBEC1_0380, // 8 s_mov_b32 s65, 0 (0x24)
            0xBEE0_0304, // c s_mov_b32 s96, s4
            0xBEDE_047E, // 10 s_mov_b64 s[94:95], exec
            0xBEDC_030A, // 14 s_mov_b32 s92, s10: the group
            0xBEDB_0380, // 18 s_mov_b32 s91, 0: the pass
        ],
    },
    // The tile and the passes; then, jumped over, what follows a pass.
    Code {
        len: 5504,
        fnv: 0x5760_82ff_a6c8_171c,
        from: 0x64,
        to: 0x98,
        every_host: true,
        words: &[
            0x935D_0606, // 64 s_mul_i32 s93, s6, s6: the passes, 1 or 4
            0xBE89_035C, // 68 s_mov_b32 s9, s92: the tile is the group
            0xBF82_000A, // 6c s_branch 0x98
            0x815B_815B, // 70 s_add_i32 s91, s91, 1
            0xBF0A_5D5B, // 74 s_cmp_lt_u32 s91, s93
            0xBF84_0006, // 78 s_cbranch_scc0 0x94
            0xBEFE_045E, // 7c s_mov_b64 exec, s[94:95]
            0x3600_0087, // 80 v_and_b32 v0, 7, v0: the thread in its group again
            0x3602_0287, // 84 v_and_b32 v1, 7, v1
            0xBE84_0360, // 88 s_mov_b32 s4, s96
            0xBE85_0380, // 8c s_mov_b32 s5, 0
            0xBF82_FFE5, // 90 s_branch 0x28
            0xBF81_0000, // 94 s_endpgm
        ],
    },
    // Half-texel gather4 UV bias at full resolution (`s6 == 2`): 0.5 * inv_size, else 0.
    // Falls through to 0xc0 (`s_nop` padding at 0xb4..0xc0; SCC is dead at 0xc0).
    Code {
        len: 5504,
        fnv: 0x5760_82ff_a6c8_171c,
        from: 0x98,
        to: 0xc0,
        every_host: true,
        words: &[
            0x81E1_FF3A, // 98 s_sub_i32 s97, s58, lit(0x00800000)
            0x0080_0000,
            0x81E2_FF3B, // a0 s_sub_i32 s98, s59, lit(0x00800000)
            0x0080_0000,
            0xBF06_8206, // a8 s_cmp_eq_u32 s6, 2
            0x8561_8061, // ac s_cselect_b32 s97, s97, 0
            0x8562_8062, // b0 s_cselect_b32 s98, s98, 0
        ],
    },
    // The group in the tile is the pass, and the tile's corner is in texels.
    Code {
        len: 5504,
        fnv: 0x5760_82ff_a6c8_171c,
        from: 0xf0,
        to: 0x100,
        every_host: true,
        words: &[
            0xBE80_035B, // f0 s_mov_b32 s0, s91
            0x8106_C106, // f4 s_add_i32 s6, s6, -1 (the title's 0xfc)
            0x8F03_0603, // f8 s_lshl_b32 s3, s3, s6: x
            0x8F02_0602, // fc s_lshl_b32 s2, s2, s6: y
        ],
    },
    // The program's two ends.
    Code {
        len: 5504,
        fnv: 0x5760_82ff_a6c8_171c,
        from: 0x29c,
        to: 0x2a0,
        every_host: true,
        words: &[
            0xBF82_FF74, // 29c s_branch 0x70 (s_endpgm)
        ],
    },
    Code {
        len: 5504,
        fnv: 0x5760_82ff_a6c8_171c,
        from: 0x14dc,
        to: 0x14e0,
        every_host: true,
        words: &[
            0xBF82_FAE4, // 14dc s_branch 0x70 (s_endpgm)
        ],
    },
    // ff6fdf23ce0b9048: the same, its table's address in `s[76:77]`.
    Code {
        len: 14336,
        fnv: 0x0af3_8db4_05c5_9ec3,
        from: 0x0,
        to: 0x28,
        every_host: true,
        words: &[
            0xBECC_0305, // 0 s_mov_b32 s76, s5 (the title's 0x1c)
            0xBE85_0380, // 4 s_mov_b32 s5, 0 (0x20)
            0xBECD_0380, // 8 s_mov_b32 s77, 0 (0x24)
            0xBEE0_0304, // c s_mov_b32 s96, s4
            0xBEDE_047E, // 10 s_mov_b64 s[94:95], exec
            0xBEDC_030A, // 14 s_mov_b32 s92, s10: the group
            0xBEDB_0380, // 18 s_mov_b32 s91, 0: the pass
        ],
    },
    // The tile and the passes; then, jumped over, what follows a pass.
    Code {
        len: 14336,
        fnv: 0x0af3_8db4_05c5_9ec3,
        from: 0x64,
        to: 0x98,
        every_host: true,
        words: &[
            0x935D_0606, // 64 s_mul_i32 s93, s6, s6: the passes, 1 or 4
            0xBE89_035C, // 68 s_mov_b32 s9, s92: the tile is the group
            0xBF82_000A, // 6c s_branch 0x98
            0x815B_815B, // 70 s_add_i32 s91, s91, 1
            0xBF0A_5D5B, // 74 s_cmp_lt_u32 s91, s93
            0xBF84_0006, // 78 s_cbranch_scc0 0x94
            0xBEFE_045E, // 7c s_mov_b64 exec, s[94:95]
            0x3600_0087, // 80 v_and_b32 v0, 7, v0: the thread in its group again
            0x3602_0287, // 84 v_and_b32 v1, 7, v1
            0xBE84_0360, // 88 s_mov_b32 s4, s96
            0xBE85_0380, // 8c s_mov_b32 s5, 0
            0xBF82_FFE5, // 90 s_branch 0x28
            0xBF81_0000, // 94 s_endpgm
        ],
    },
    // Half-texel gather4 UV bias at full resolution (`s6 == 2`): 0.5 * inv_size, else 0.
    // Falls through to 0xc0 (`s_nop` padding at 0xb4..0xc0; SCC is dead at 0xc0).
    Code {
        len: 14336,
        fnv: 0x0af3_8db4_05c5_9ec3,
        from: 0x98,
        to: 0xc0,
        every_host: true,
        words: &[
            0x81E1_FF46, // 98 s_sub_i32 s97, s70, lit(0x00800000)
            0x0080_0000,
            0x81E2_FF47, // a0 s_sub_i32 s98, s71, lit(0x00800000)
            0x0080_0000,
            0xBF06_8206, // a8 s_cmp_eq_u32 s6, 2
            0x8561_8061, // ac s_cselect_b32 s97, s97, 0
            0x8562_8062, // b0 s_cselect_b32 s98, s98, 0
        ],
    },
    // The group in the tile is the pass, and the tile's corner is in texels.
    Code {
        len: 14336,
        fnv: 0x0af3_8db4_05c5_9ec3,
        from: 0xf0,
        to: 0x100,
        every_host: true,
        words: &[
            0xBE80_035B, // f0 s_mov_b32 s0, s91
            0x8106_C106, // f4 s_add_i32 s6, s6, -1 (the title's 0xfc)
            0x8F03_0603, // f8 s_lshl_b32 s3, s3, s6: x
            0x8F02_0602, // fc s_lshl_b32 s2, s2, s6: y
        ],
    },
    // The program's two ends.
    Code {
        len: 14336,
        fnv: 0x0af3_8db4_05c5_9ec3,
        from: 0x2a8,
        to: 0x2ac,
        every_host: true,
        words: &[
            0xBF82_FF71, // 2a8 s_branch 0x70 (s_endpgm)
        ],
    },
    Code {
        len: 14336,
        fnv: 0x0af3_8db4_05c5_9ec3,
        from: 0x376c,
        to: 0x3770,
        every_host: true,
        words: &[
            0xBF82_F240, // 376c s_branch 0x70 (s_endpgm)
        ],
    },
]
