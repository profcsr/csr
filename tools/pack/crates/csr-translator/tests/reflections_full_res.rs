//! The full-resolution reflection and water rules (`csr_translator::emit::by_hash`: `REFLECTIONS`,
//! `WATER_RESOLVE`, `LDS_BYTES`, read here from their data files) on their own: each fits its
//! stretch, the cache of the temporal resolves holds what either resolution reads and fits its LDS,
//! and the rules' words, run a lane at a time, give the title's values at the console's half
//! resolution and the right ones at full. Adapted from tequila's `by_hash/reflection_tests.rs`
//! (recompdev/tequila main d2f9bf172d, GPL-3.0-or-later), itself after MarkPorohnja's VODKA #902
//! tests.
//!
//! Against the title's own programs: their containers in a file of collected programs
//! (`csr-pack --only <hashes> --collect <file>`) at `LARP_REFLECTION_CONTAINERS`. For each program a
//! rule is for, the title's instructions at every place a rule changes are those [`TITLE`] names,
//! nothing else changes, and the program translates (and the DXIL validator, when there is one,
//! takes it). Without the file that test is skipped.

use csr_translator::emit;
use csr_translator::gfx10;

/// `by_hash::Code`, as the data files write it.
#[allow(dead_code)]
struct Code {
    len: usize,
    fnv: u64,
    from: usize,
    to: usize,
    words: &'static [u32],
    every_host: bool,
}

const REFLECTIONS: &[Code] = include!("../src/emit/by_hash/reflections.rs");
const WATER_RESOLVE: &[Code] = include!("../src/emit/by_hash/water_resolve.rs");
const LDS_BYTES: &[(usize, u64, u32)] = include!("../src/emit/by_hash/lds_bytes.rs");

const OPAQUE: u64 = 0x425f_4f8e_ab8c_7578; // 71883e40620a567a
const ALPHA: u64 = 0x4a91_3b36_d8c4_f41d; // 34992f2b65a789a5
const TR1_OPAQUE_STATS: u64 = 0x7e3c_ed6b_269c_dc97; // 0ffd3b911e35e7d0
const TR1_OPAQUE: u64 = 0x1b47_fc62_14f0_1eab; // 6547aeeef562cc81
const TR1_WATER: u64 = 0x9182_a516_b505_e2ab; // cdaa46da629ca631
const STD: u64 = 0x5760_82ff_a6c8_171c; // 63381c3250b287fa
const FULL: u64 = 0x0af3_8db4_05c5_9ec3; // ff6fdf23ce0b9048
const WATER: u64 = 0x50dd_1599_dd20_8467; // 9a33a94e28209a2f

fn length(fnv: u64) -> usize {
    match fnv {
        OPAQUE | TR1_OPAQUE_STATS => 8512,
        ALPHA => 9728,
        TR1_OPAQUE => 7168,
        TR1_WATER => 6272,
        STD => 5504,
        FULL => 14336,
        WATER => 78528,
        _ => unreachable!(),
    }
}

fn rules(fnv: u64) -> impl Iterator<Item = &'static Code> {
    REFLECTIONS.iter().chain(WATER_RESOLVE).filter(move |r| r.fnv == fnv && r.len == length(fnv))
}

fn rule(fnv: u64, from: usize) -> &'static Code {
    rules(fnv).find(|r| r.from == from).unwrap()
}

fn lds(fnv: u64) -> Option<u32> {
    LDS_BYTES.iter().find(|e| e.0 == length(fnv) && e.1 == fnv).map(|e| e.2)
}

const S_NOP: u32 = 0xBF80_0000;

#[test]
fn every_rule_fits_its_stretch_and_only_the_resolves_take_more_lds() {
    for r in REFLECTIONS.iter().chain(WATER_RESOLVE) {
        assert!(r.every_host, "{:x} at {:x}", r.fnv, r.from);
        assert!(r.from < r.to && r.to <= r.len && r.from % 4 == 0 && r.to % 4 == 0);
        assert!(r.words.len() * 4 <= r.to - r.from, "{:x} at {:x}", r.fnv, r.from);
    }
    for (fnv, count, allocation) in [
        (OPAQUE, 10, Some(4608)),
        (ALPHA, 15, Some(4608)),
        (TR1_OPAQUE_STATS, 10, Some(4608)),
        (TR1_OPAQUE, 10, Some(4608)),
        (TR1_WATER, 12, Some(4608)),
        (STD, 11, None),
        (FULL, 11, None),
        (WATER, 5, None),
    ] {
        assert_eq!(rules(fnv).count(), count, "{fnv:x}");
        assert_eq!(lds(fnv), allocation, "{fnv:x}");
        // Padding with s_nop only where the title's words that go are more than the rule's (the head,
        // the division gone and the water's setup); every other rule fills its stretch exactly.
        let mut taken = vec![false; length(fnv)];
        for r in rules(fnv) {
            let padding = match (fnv, r.from) {
                (STD | FULL, 0) | (STD | FULL, 0x98) => 3,
                (WATER, 0x88) => 16,
                (WATER, 0x11e8c) => 1,
                _ => 0,
            };
            assert_eq!(r.to, r.from + 4 * (r.words.len() + padding), "{fnv:x} at {:x}", r.from);
            assert!(!taken[r.from..r.to].contains(&true), "{fnv:x} at {:x}", r.from);
            taken[r.from..r.to].fill(true);
        }
    }
    for &(len, fnv, bytes) in LDS_BYTES {
        assert!(REFLECTIONS.iter().any(|r| r.len == len && r.fnv == fnv));
        assert!(bytes % 512 == 0 && (3332 + 4 * 256..=32 * 1024).contains(&bytes));
        assert_eq!(LDS_BYTES.iter().filter(|e| (e.0, e.1) == (len, fnv)).count(), 1);
    }
}

/// `words` in SP3 syntax (all these programs are of 64-lane waves).
fn text(words: &[u32]) -> Vec<String> {
    text_at(0, words)
}

/// `words`, which start at `at` in their program, in SP3 syntax, with a branch as its name and
/// its target's place in the program (`s_branch 0xc0`): a branch's word holds the distance in
/// words from the instruction after it.
fn text_at(at: usize, words: &[u32]) -> Vec<String> {
    let own = |w: u32| matches!(w >> 16, 0xBF81 | 0xBF82 | 0xBF84 | 0xBF85 | 0xBF87);
    let plain: Vec<u32> = words.iter().map(|&w| if own(w) { S_NOP } else { w }).collect();
    let mut bytes: Vec<u8> = plain.iter().flat_map(|w| w.to_le_bytes()).collect();
    bytes.extend(0xBF81_0000u32.to_le_bytes()); // s_endpgm, so the decoder ends there
    let insts = gfx10::decode(&bytes).unwrap();
    let mut out: Vec<String> = insts[..insts.len() - 1].iter().map(|i| i.text(true)).collect();
    if words.iter().any(|&w| own(w)) {
        assert_eq!(out.len(), words.len(), "a branch among instructions of two words");
        for (k, &w) in words.iter().enumerate().filter(|(_, w)| own(**w)) {
            let to = (at + 4 * k + 4).wrapping_add_signed(4 * isize::from(w as u16 as i16));
            out[k] = match w >> 16 {
                0xBF81 => "s_endpgm".to_owned(),
                0xBF82 => format!("s_branch {to:#x}"),
                0xBF84 => format!("s_cbranch_scc0 {to:#x}"),
                0xBF85 => format!("s_cbranch_scc1 {to:#x}"),
                0xBF87 => format!("s_cbranch_vccnz {to:#x}"),
                _ => unreachable!(),
            };
        }
    }
    out
}

fn words_of(fnv: u64) -> Vec<u32> {
    rules(fnv).flat_map(|r| r.words.iter().copied()).collect()
}

#[test]
fn the_cache_has_sixteen_entries_a_column() {
    for (fnv, at) in [
        (OPAQUE, &[0x2a8, 0x3a8, 0x478, 0x668, 0x7e8, 0x868, 0x938, 0xa08, 0xad8, 0xba4][..]),
        (ALPHA, &[0x2d0, 0x39c, 0x470, 0x8c8, 0xa48, 0xab0, 0xb6c, 0xbd0, 0xc98, 0xd00, 0xdd8, 0x1008, 0x1020, 0x12b8, 0x12d0][..]),
        (TR1_OPAQUE_STATS, &[0x230, 0x330, 0x400, 0x5a0, 0x710, 0x770, 0x840, 0x910, 0x9e0, 0xab0][..]),
        (TR1_OPAQUE, &[0x220, 0x320, 0x3f0, 0x594, 0x700, 0x760, 0x830, 0x900, 0x9d0, 0xaa0][..]),
        (TR1_WATER, &[0x210, 0x2b4, 0x388, 0x688, 0x838, 0x8a0, 0x978, 0xa50, 0xad0, 0xb38, 0xc10, 0xce8][..]),
    ] {
        assert!(rules(fnv).map(|r| r.from).eq(at.iter().copied()), "{fnv:x}");
        // every rule: the fill's x and y, the entry, the position's place, the test, a column's or a
        // pixel's entry `<< 4`, or a position's read at 3332
        for t in text(&words_of(fnv)) {
            assert!(
                t.contains(", 15, ")
                    || t.starts_with("v_lshrrev_b32") && t.contains(", 4, ")
                    || t.contains(", 4, ") && t.starts_with("v_lshl_add_u32")
                    || t.starts_with("v_add_lshl_u32") && t.ends_with(", 4")
                    || t.starts_with("v_lshlrev_b32") && t.contains(", 4, ")
                    || t.ends_with("offset:3332")
                    || t == format!("v_cmpx_le_u32 exec, lit(0x00000080), {}", t.rsplit(", ").next().unwrap()),
                "{fnv:x}: {t}"
            );
        }
    }
    assert_eq!(
        text(&words_of(OPAQUE)),
        [
            "v_and_b32 v11, 15, v7",
            "v_lshrrev_b32 v12, 4, v7",
            "v_lshl_add_u32 v11, v11, 4, v12",
            "ds_write_b32 v19, v12 offset:3332",
            "v_cmpx_le_u32 exec, lit(0x00000080), v7",
            "v_lshl_add_u32 v6, v12, 4, v11",
            "v_add_lshl_u32 v39, s12, v12, 4",
            "ds_read_b32 v43, v43 offset:3332",
            "ds_read_b32 v43, v43 offset:3332",
            "ds_read_b32 v43, v43 offset:3332",
            "ds_read_b32 v43, v43 offset:3332",
            "ds_read_b32 v42, v42 offset:3332",
        ]
    );
}

/// The positions start behind the colours of entries 0..255 (three dwords each from byte 260, or
/// 256 without an LDS[0] word, which the rules leave where they are) and end inside the program's
/// LDS.
#[test]
fn the_cache_fits_its_lds() {
    for (fnv, accesses) in [(OPAQUE, 6), (ALPHA, 6), (TR1_OPAQUE_STATS, 6), (TR1_OPAQUE, 6), (TR1_WATER, 7)] {
        let offsets: Vec<u32> = text(&words_of(fnv))
            .iter()
            .filter(|t| t.starts_with("ds_"))
            .map(|t| t.rsplit("offset:").next().unwrap().parse().unwrap())
            .collect();
        assert_eq!(offsets.len(), accesses, "{fnv:x}");
        assert!(offsets.iter().all(|&o| o == 3332), "{fnv:x}: {offsets:?}");
        assert!(3332 >= 260 + 12 * 256 && 3332 + 4 * 256 <= lds(fnv).unwrap(), "{fnv:x}");
    }
}

/// A model of the cache's two layouts, the console's (8 entries a column, 64 filled) and the
/// rules' (16 a column, 192 filled): the fill puts the texel at (x, y) of the cache's corner at
/// entry `(x << shift) + y`, a pixel reads `(x << shift) + y`. At half resolution (x, y in
/// 0..8) every read gets the console's texel; at full (0..12) the rules' gets the texel it asks
/// for, where the console's gets a wrong one or none.
#[test]
fn the_cache_reads_the_consoles_texels_at_half_resolution() {
    let fill = |columns: u32, passes: u32| {
        let mut cache = vec![None; 256];
        for thread in 0..64u32 {
            for pass in 0..passes {
                let i = thread + 64 * pass;
                let (x, y) = (i & (columns - 1), i >> columns.trailing_zeros());
                cache[((x << columns.trailing_zeros()) + y) as usize] = Some((x, y));
            }
        }
        cache
    };
    let (console, ours) = (fill(8, 1), fill(16, 3));
    let read = |cache: &[Option<(u32, u32)>], shift: u32, x: u32, y: u32| cache.get(((x << shift) + y) as usize).copied().flatten();
    for x in 0..8 {
        for y in 0..8 {
            assert_eq!(read(&console, 3, x, y), Some((x, y)));
            assert_eq!(read(&ours, 4, x, y), read(&console, 3, x, y));
        }
    }
    let mut wrong = 0;
    for x in 0..12 {
        for y in 0..12 {
            assert_eq!(read(&ours, 4, x, y), Some((x, y)));
            wrong += usize::from(read(&console, 3, x, y) != Some((x, y)));
        }
    }
    // (the console's gets each texel outside the 8 x 8 wrong: a row past 8 is the next column's)
    assert_eq!(wrong, 12 * 12 - 8 * 8);
}

/// The registers of a wave as a pass's scalar code and one thread's `v0`, `v1`, `v3` see them, and
/// the few instructions of the rules and of the title's code after them.
#[derive(Default)]
struct Lane {
    r: std::collections::HashMap<String, u32>,
    scc: bool,
}

impl Lane {
    fn get(&self, op: &str) -> u32 {
        if let Some(hex) = op.strip_prefix("lit(0x").and_then(|s| s.strip_suffix(')')) {
            return u32::from_str_radix(hex, 16).unwrap();
        }
        match op.parse::<i64>() {
            Ok(n) => n as u32,
            Err(_) => *self.r.get(op).unwrap_or_else(|| panic!("{op} read before it is written")),
        }
    }

    fn run(&mut self, text: &str) {
        let (name, ops) = text.split_once(' ').unwrap();
        let ops: Vec<&str> = ops.split(", ").collect();
        if name == "s_mov_b64" {
            // the masks: nothing of a lane's own
            return;
        }
        let (a, b) = (ops.get(1).map(|o| self.get(o)), ops.get(2).map(|o| self.get(o)));
        let value = match name {
            "s_mov_b32" => a.unwrap(),
            "v_cvt_u32_f32" => f32::from_bits(a.unwrap()) as u32,
            "s_mul_i32" => a.unwrap().wrapping_mul(b.unwrap()),
            "s_add_i32" | "v_add_nc_u32" => a.unwrap().wrapping_add(b.unwrap()),
            "s_sub_i32" => a.unwrap().wrapping_sub(b.unwrap()),
            "s_lshr_b32" => a.unwrap() >> b.unwrap(),
            "s_lshl_b32" => a.unwrap() << b.unwrap(),
            "s_and_b32" | "v_and_b32" => a.unwrap() & b.unwrap(),
            "s_cselect_b32" => {
                if self.scc {
                    a.unwrap()
                } else {
                    b.unwrap()
                }
            }
            // dst = b << a, dst = b >> a
            "v_lshlrev_b32" => b.unwrap() << a.unwrap(),
            "v_lshrrev_b32" => b.unwrap() >> a.unwrap(),
            "s_cmp_lt_u32" => {
                self.scc = self.get(ops[0]) < a.unwrap();
                return;
            }
            "s_cmp_eq_u32" => {
                self.scc = self.get(ops[0]) == a.unwrap();
                return;
            }
            _ => panic!("instruction {text}"),
        };
        self.r.insert(ops[0].to_owned(), value);
    }
}

#[test]
fn the_filters_store_by_s90_and_gather_at_their_own_pixel() {
    for (fnv, inv_x, inv_y, gather_at, v15_at, skip_at, store4_at, store4_lbl, v15_src, v8_reg, v23_reg) in [
        (STD, "s58", "s59", 0x254, 0x13ac, 0x13bc, 0x14a4, "0x1488", "v7", "v8", "v23"),
        (FULL, "s70", "s71", 0x260, 0x363c, 0x364c, 0x3734, "0x3718", "v10", "v11", "v19"),
    ] {
        assert_eq!(text(rule(fnv, 0xcc).words), ["s_sub_i32 s90, 2, s6"]);
        assert_eq!(
            text(rule(fnv, 0x98).words),
            [
                format!("s_sub_i32 s97, {inv_x}, lit(0x00800000)"),
                format!("s_sub_i32 s98, {inv_y}, lit(0x00800000)"),
                "s_cmp_eq_u32 s6, 2".to_owned(),
                "s_cselect_b32 s97, s97, 0".to_owned(),
                "s_cselect_b32 s98, s98, 0".to_owned(),
            ]
        );
        assert_eq!(
            text(rule(fnv, gather_at).words),
            [
                format!("v_fma_f32 v2, {inv_x}, v7, s97"),
                format!("v_fma_f32 v3, {inv_y}, v8, s98"),
                "s_mov_b32 s3, 0".to_owned(),
                "image_gather4_lz v[2:5], v[2:3], s[8:15], s[0:3] dmask:0x2 dim:SQ_RSRC_IMG_2D".to_owned(),
            ]
        );
        assert_eq!(
            text(rule(fnv, v15_at).words),
            [format!("v_cmp_ne_u32 vcc, 0, {v15_src}"), "v_cndmask_b32 v10, 1.0, -1.0, vcc".to_owned(), format!("v_mul_legacy_f32 v15, {v23_reg}, v10")]
        );
        assert_eq!(
            text_at(skip_at, rule(fnv, skip_at).words),
            [
                "s_cmp_eq_u32 s90, 0".to_owned(),
                format!("s_cbranch_scc1 {store4_lbl}"),
                format!("v_and_b32 {v8_reg}, 4, v2"),
                "s_mov_b64 s[0:1], exec".to_owned(),
                "v_cmpx_ne_u32 exec, 0, v2".to_owned(),
                format!("v_cmpx_eq_u32 exec, 0, {v8_reg}"),
            ]
        );
        assert_eq!(text(rule(fnv, store4_at).words), ["v_lshlrev_b32 v3, s90, v1", "v_lshlrev_b32 v2, s90, v0"]);
        // Run: at half resolution (`s6` 1) no bias, the four stores at the texel's pixels; at full
        // (`s6` 2) the gather's own texel is the pixel, and only its store, at the pixel.
        let bias = text(rule(fnv, 0x98).words);
        let s90 = text(rule(fnv, 0xcc).words);
        let skip = text_at(skip_at, rule(fnv, skip_at).words);
        let store4 = text(rule(fnv, store4_at).words);
        for (w, h) in [(1920u32, 1080u32), (2656, 1104), (3840, 2160)] {
            for s6 in [1u32, 2] {
                let mut lane = Lane::default();
                let inv_w = 1.0f32 / (w as f32 / (3 - s6) as f32);
                let inv_h = 1.0f32 / (h as f32 / (3 - s6) as f32);
                lane.r.insert("s6".to_owned(), s6);
                lane.r.insert(inv_x.to_owned(), inv_w.to_bits());
                lane.r.insert(inv_y.to_owned(), inv_h.to_bits());
                for inst in bias.iter().chain(&s90) {
                    lane.run(inst);
                }
                assert_eq!(lane.get("s90"), 2 - s6);
                let (bx, by) = (f32::from_bits(lane.get("s97")), f32::from_bits(lane.get("s98")));
                if s6 == 1 {
                    assert_eq!((bx.to_bits(), by.to_bits()), (0, 0), "the title's coordinates, bit for bit");
                } else {
                    assert_eq!((bx, by), (0.5 * inv_w, 0.5 * inv_h));
                    for x in [0u32, 1, w / 2, w - 1] {
                        let u = inv_w.mul_add(x as f32 + 0.5, bx);
                        let t = f64::from(u) * f64::from(w) - 0.5;
                        assert_eq!(t.floor() as u32, x, "w={w} x={x} t={t}");
                    }
                }
                lane.run(&skip[0]);
                assert_eq!(lane.scc, s6 == 2, "full resolution skips stores 1 to 3");
                for (x, y) in [(0u32, 0u32), (1, 0), (257, 129), (1327, 551), (w - 1, h - 1)] {
                    lane.r.insert("v0".to_owned(), x);
                    lane.r.insert("v1".to_owned(), y);
                    for inst in &store4 {
                        lane.run(inst);
                    }
                    let want = if s6 == 1 { (2 * x, 2 * y) } else { (x, y) };
                    assert_eq!((lane.get("v2"), lane.get("v3")), want, "{fnv:x}: s6={s6} ({x}, {y})");
                }
            }
        }
    }
}

/// The tiles' rules: where each starts, and its instructions.
fn tile_rules(fnv: u64) -> Vec<(usize, Vec<String>)> {
    rules(fnv).filter(|r| matches!(r.from, 0x0 | 0x64 | 0xf0 | 0x29c | 0x2a8 | 0x14dc | 0x376c)).map(|r| (r.from, text_at(r.from, r.words))).collect()
}

/// A group of the title's dispatch filters its tile, the one the list names at the group's number:
/// at half resolution in one pass, the 8 x 8 texels at the list's corner; at full resolution in
/// four, the 16 x 16 texels at twice it, each once.
#[test]
fn a_group_filters_its_tile() {
    // The title's code between the rules and the texel, SpatialFilter_Std's 0x100-0x124 without the
    // conversion at 0x120 (SpatialFilter's is the same): `v3` is 1 at full resolution and 0 at half
    // (0xe0-0xe8), `s3, s2` the tile's corner from the list (0xd4, 0xdc).
    let title = text(&[0xD516_0003, 0x0000_0103, 0x8701_0600, 0x8F01_8301, 0x3406_0683, 0x8101_0301, 0x4A00_0001, 0x4A06_0602, 0x4A02_0303]);
    assert_eq!(
        title,
        [
            "v_lshrrev_b32 v3, v3, s0",
            "s_and_b32 s1, s0, s6",
            "s_lshl_b32 s1, s1, 3",
            "v_lshlrev_b32 v3, 3, v3",
            "s_add_i32 s1, s1, s3",
            "v_add_nc_u32 v0, s1, v0",
            "v_add_nc_u32 v3, s2, v3",
            "v_add_nc_u32 v1, v3, v1",
        ]
    );
    for (fnv, table, early, last) in [(STD, 64, 0x29c, 0x14dc), (FULL, 76, 0x2a8, 0x376c)] {
        let rules = tile_rules(fnv);
        assert_eq!(rules.iter().map(|r| r.0).collect::<Vec<_>>(), [0x0, 0x64, 0xf0, early, last], "{fnv:x}");
        assert_eq!(
            rules[0].1,
            [
                format!("s_mov_b32 s{table}, s5").as_str(),
                "s_mov_b32 s5, 0",
                format!("s_mov_b32 s{}, 0", table + 1).as_str(),
                "s_mov_b32 s96, s4",
                "s_mov_b64 s[94:95], exec",
                "s_mov_b32 s92, s10",
                "s_mov_b32 s91, 0",
            ]
        );
        assert_eq!(
            rules[1].1,
            [
                "s_mul_i32 s93, s6, s6",
                "s_mov_b32 s9, s92",
                "s_branch 0x98",
                "s_add_i32 s91, s91, 1",
                "s_cmp_lt_u32 s91, s93",
                "s_cbranch_scc0 0x94",
                "s_mov_b64 exec, s[94:95]",
                "v_and_b32 v0, 7, v0",
                "v_and_b32 v1, 7, v1",
                "s_mov_b32 s4, s96",
                "s_mov_b32 s5, 0",
                "s_branch 0x28",
                "s_endpgm",
            ]
        );
        assert_eq!(rules[2].1, ["s_mov_b32 s0, s91", "s_add_i32 s6, s6, -1", "s_lshl_b32 s3, s3, s6", "s_lshl_b32 s2, s2, s6"]);
        assert_eq!(rules[3].1, ["s_branch 0x70"]);
        assert_eq!(rules[4].1, ["s_branch 0x70"]);
        let (head, tile, corner) = (&rules[0].1, &rules[1].1, &rules[2].1);
        for (s6, group, (x, y)) in [(1u32, 7u32, (40u32, 16u32)), (2, 7, (40, 16)), (2, 0, (0, 0)), (2, 11_453, (1320, 544))] {
            let mut texels = Vec::new();
            for thread in 0..64u32 {
                let mut lane = Lane::default();
                for (reg, value) in [("s4", 0x1000), ("s5", 0x2000), ("s10", group), ("v0", thread & 7), ("v1", thread >> 3)] {
                    lane.r.insert(reg.to_owned(), value);
                }
                head.iter().for_each(|t| lane.run(t));
                let mut passes = 0;
                loop {
                    // 0x28-0x60, the title's: `s6`
                    lane.r.insert("s6".to_owned(), s6);
                    lane.run(&tile[0]);
                    lane.run(&tile[1]);
                    // 0xc0-0xec, the title's: the list's entry at `s9`, and `v3`
                    assert_eq!(lane.get("s9"), group, "{fnv:x}: the list's entry is the group's");
                    for (reg, value) in [("s3", x), ("s2", y), ("v3", s6 - 1)] {
                        lane.r.insert(reg.to_owned(), value);
                    }
                    corner.iter().chain(&title).for_each(|t| lane.run(t));
                    texels.push((lane.get("v0"), lane.get("v1")));
                    passes += 1;
                    assert!(passes <= 4, "filter did not end");
                    // the body loads over `s4`, `s5` and the group's number
                    for reg in ["s4", "s5", "s10"] {
                        lane.r.insert(reg.to_owned(), 0xDEAD_BEEF);
                    }
                    // the program's end: 0x70
                    lane.run(&tile[3]);
                    lane.run(&tile[4]);
                    if !lane.scc {
                        break;
                    }
                    tile[6..11].iter().for_each(|t| lane.run(t));
                    assert_eq!((lane.get("v0"), lane.get("v1")), (thread & 7, thread >> 3), "{fnv:x}: the thread again");
                    assert_eq!((lane.get("s4"), lane.get("s5")), (0x1000, 0), "{fnv:x}: the head's");
                }
                assert_eq!(passes, s6 * s6, "{fnv:x}: passes");
            }
            let side = 8 * s6;
            let (x0, y0) = (x << (s6 - 1), y << (s6 - 1));
            let mut want: Vec<(u32, u32)> = (0..side).flat_map(|j| (0..side).map(move |i| (x0 + i, y0 + j))).collect();
            want.sort_unstable();
            texels.sort_unstable();
            assert_eq!(texels, want, "{fnv:x}: s6 {s6}, group {group}, corner ({x}, {y})");
        }
    }
}

#[test]
fn the_water_history_halves_only_the_half_resolution_candidates() {
    let r = rule(WATER, 0x11e8c);
    assert_eq!(r.to, 0x11ea8);
    let insts = text_at(r.from, r.words);
    assert_eq!(
        insts,
        [
            "s_and_b64 vcc, exec, s[6:7]",
            "v_cvt_u32_f32 v14, v14",
            "v_cvt_u32_f32 v15, v15",
            "s_cbranch_vccnz 0x11f48",
            "v_lshrrev_b32 v14, 1, v14",
            "v_lshrrev_b32 v15, 1, v15",
        ]
    );
    // the title's `uint(p * 0.5)` against the rule's `uint(p) >> 1`, for candidates that are pixels
    // and for those between
    for (cx, cy) in [(1u32, 1u32), (1280, 719), (3838, 2158), (16382, 16382)] {
        for x in cx - 1..=cx + 1 {
            for y in cy - 1..=cy + 1 {
                for half in [0.0f32, 0.25, 0.5, 0.75] {
                    let mut lane = Lane::default();
                    lane.r.insert("v14".to_owned(), (x as f32 + half).to_bits());
                    lane.r.insert("v15".to_owned(), (y as f32 + half).to_bits());
                    for inst in insts[1..3].iter().chain(&insts[4..]) {
                        lane.run(inst);
                    }
                    let title = |p: u32| (0.5 * (p as f32 + half)) as u32;
                    assert_eq!((lane.get("v14"), lane.get("v15")), (title(x), title(y)));
                }
            }
        }
    }
}

#[test]
fn the_water_writes_each_pixel_once_at_both_resolutions() {
    let head = text(rule(WATER, 0x88).words);
    let shifts = text(rule(WATER, 0x1d0).words);
    let packed = rule(WATER, 0x12f7c);
    assert_eq!(text_at(packed.from, packed.words), ["s_branch 0x12f8c"]);
    let tail = rule(WATER, 0x12f8c);
    assert_eq!((tail.from, tail.to), (0x12f8c, 0x12fa4));
    assert_eq!(text(&tail.words[..2]), ["v_add_nc_u32 v6, 1, v0", "s_and_b64 vcc, exec, s[8:9]"]);
    let compare = text(&tail.words[2..3]);
    assert_eq!(compare, ["s_cmp_eq_u32 s96, 0"]);
    assert_eq!(text(&tail.words[3..5]), ["image_store v[13:16], v[0:1], s[0:7] dmask:0xf dim:SQ_RSRC_IMG_2D unorm"]);
    assert_eq!(text_at(tail.to - 4, &tail.words[5..]), ["s_cbranch_scc1 0x131d4"]);
    for scale in [1u32, 2] {
        let groups = scale * scale;
        let mut pixels = std::collections::HashSet::new();
        for group in 0..groups * 2 {
            for thread in 0..64 {
                let mut lane = Lane::default();
                for (name, value) in [("s75", scale), ("s16", groups), ("s10", group)] {
                    lane.r.insert(name.to_owned(), value);
                }
                for inst in &head {
                    lane.run(inst);
                }
                // the title's division by `s16` (0x88-0xdc and 0x144-0x148): quotient and remainder
                assert_eq!((lane.get("s6"), lane.get("s17")), (group / groups, group % groups));
                assert!(lane.get("s17") < groups, "0x144 takes `s17` as it is");
                let (tile, quarter) = (group / groups, group % groups);
                let x = tile * scale * 8 + quarter % scale * 8 + thread % 8;
                let y = quarter / scale * 8 + thread / 8;
                lane.r.insert("v10".to_owned(), x);
                lane.r.insert("v11".to_owned(), y);
                for inst in &shifts {
                    lane.run(inst);
                }
                let base = (lane.get("v0"), lane.get("v1"));
                assert_eq!(base, (x * 2 / scale, y * 2 / scale));
                lane.run(&compare[0]);
                let side = if lane.scc { 1 } else { 2 };
                assert_eq!(side, 2 / scale);
                for dy in 0..side {
                    for dx in 0..side {
                        let pixel = (base.0 + dx, base.1 + dy);
                        assert!(pixel.0 < 32 && pixel.1 < 16 && pixels.insert(pixel), "{pixel:?}");
                    }
                }
            }
        }
        assert_eq!(pixels.len(), 32 * 16);
    }
}

/// The containers of a file of collected programs: `VICPSHD1`, then each behind its length.
fn collected(data: &[u8]) -> Vec<&[u8]> {
    let mut rest = data.strip_prefix(b"VICPSHD1").expect("a file of collected programs");
    let mut out = Vec::new();
    while let Some((len, behind)) = rest.split_first_chunk::<4>() {
        let Some((one, behind)) = behind.split_at_checked(u32::from_le_bytes(*len) as usize) else { break };
        out.push(one);
        rest = behind;
    }
    out
}

fn hash(container: &[u8]) -> u64 {
    u64::from_be_bytes(blake3::hash(container).as_bytes()[..8].try_into().unwrap())
}

/// The instructions of `code` reachable from its start: (offset, bytes, SP3 syntax).
fn decoded(code: &[u8]) -> Vec<(usize, usize, String)> {
    gfx10::decode(code).expect("decodes").into_iter().map(|i| (i.offset, 4 * i.words.len(), i.text(true))).collect()
}

/// The instructions of `t` with a byte in `from..to`.
fn within(t: &[(usize, usize, String)], from: usize, to: usize) -> Vec<String> {
    t.iter().filter(|(at, len, _)| *at < to && at + len > from).map(|(_, _, s)| s.clone()).collect()
}

/// The stretches where `a` and `b` differ, two words apart or less joined.
fn changed(a: &[u8], b: &[u8]) -> Vec<(usize, usize)> {
    let mut out: Vec<(usize, usize)> = Vec::new();
    for at in (0..a.len()).step_by(4) {
        if a[at..at + 4] != b[at..at + 4] {
            match out.last_mut() {
                Some(last) if last.1 + 8 >= at => last.1 = at + 4,
                _ => out.push((at, at + 4)),
            }
        }
    }
    out
}

/// Every stretch the rules change in the title's programs, as the disassembler reads the title's
/// code and the code with the rules (both decoded from the program's start): (program, stretch,
/// the title's instructions, the rules'). Read off the containers of the title and checked by hand
/// against each rule's comment (2026-12-25).
const TITLE: &[(u64, usize, usize, &[&str], &[&str])] = &include!("reflections_full_res/title.rs");

#[test]
fn the_rules_change_only_their_words_in_the_titles_programs_and_translate() {
    let Some(path) = std::env::var_os("LARP_REFLECTION_CONTAINERS") else {
        eprintln!("LARP_REFLECTION_CONTAINERS not set: skipped");
        return;
    };
    // as `csr-pack` makes the pack for the user's card (`csr_pack::set_card`, `amd-64-rdna2`)
    emit::set_native_binding(true);
    emit::set_view_heap_limit(999_999);
    emit::set_view_title_limit(606_782);
    emit::set_host_amd(true);
    emit::set_host_rdna2(true);
    emit::set_host_amd_arch(emit::amd_arch_of(0x73df));
    emit::set_host_nvidia(false);
    emit::set_host_max_wave(64);
    emit::set_host_uses_native_f16(emit::resolve_host_native_f16(true, false, false, emit::host_native_f16_override()));
    let data = std::fs::read(&path).expect("the file of collected programs");
    let mut seen = std::collections::BTreeSet::new();
    let mut stretches_seen = 0;
    for container in collected(&data) {
        let h = hash(container);
        let c = csr_translator::Container::parse(container).unwrap();
        let Some(dxil) = c.part(csr_translator::FourCC::DXIL) else { continue };
        let Ok(mut programs) = csr_translator::native_programs(dxil.data) else { continue };
        let n = programs.remove(0);
        if h == 0x9a33_a94e_2820_9a2f {
            // the views the renderer compares (`csr-pc` `render/water_record.rs`: table 1, entries 13 and 16 of 32 bytes)
            use csr_translator::{ResourceType, RootType};
            let has = |kind: ResourceType, dwords: u32| n.used.iter().any(|u| u.kind == kind && u.root == RootType::Table && u.slot == 1 && u.table_offset_dwords == dwords);
            assert!(has(ResourceType::Srv, 13 * 8) && has(ResourceType::Uav, 16 * 8), "the water resolve's views");
        }
        let patched = n.patched_code();
        assert_eq!(patched.len(), n.code.len());
        let stretches = changed(&n.code, &patched);
        let expected: Vec<_> = TITLE.iter().filter(|e| e.0 == h).collect();
        if stretches.is_empty() && expected.is_empty() {
            continue;
        }
        let (before, after) = (decoded(&n.code), decoded(&patched));
        let got: Vec<(usize, usize, Vec<String>, Vec<String>)> =
            stretches.iter().map(|&(from, to)| (from, to, within(&before, from, to), within(&after, from, to))).collect();
        if std::env::var_os("LARP_REFLECTION_DUMP").is_some() {
            for (from, to, t, r) in &got {
                eprintln!("{h:016x} {from:#x}..{to:#x}\n  title: {t:?}\n  rule:  {r:?}");
            }
        }
        assert_eq!(got.len(), expected.len(), "{h:016x}: the stretches changed");
        for ((from, to, t, r), e) in got.iter().zip(&expected) {
            assert_eq!((*from, *to), (e.1, e.2), "{h:016x}");
            assert_eq!(t, &e.3.to_vec(), "{h:016x} at {from:#x}: the title's code");
            assert_eq!(r, &e.4.to_vec(), "{h:016x} at {from:#x}: the rules' code");
            stretches_seen += 1;
        }
        let mut s = emit::translate(container).unwrap_or_else(|e| panic!("{h:016x} translates: {e}"));
        match emit::validator::Validator::load(emit::validator::Validator::default_path().as_deref()) {
            Ok(mut v) => v.validate(&mut s.dxil).unwrap_or_else(|e| panic!("{h:016x}: the DXIL validator: {e}")),
            Err(e) => eprintln!("no DXIL validator ({e}): not validated"),
        }
        seen.insert(h);
    }
    let all: std::collections::BTreeSet<u64> = TITLE.iter().map(|e| e.0).collect();
    assert_eq!(seen, all, "every program of the rules in the file");
    assert_eq!(stretches_seen, TITLE.len());
}
