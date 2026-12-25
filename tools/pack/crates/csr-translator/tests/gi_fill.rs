//! `LARP_GI_DISOCCLUSION_FIX` (`csr_translator::emit::gi_fill`, vodka #3801): the code it adds to
//! the title's GI temporal pass, read back by the decoder the translation uses; and, given the
//! title's container (`LARP_GI_FILL_CONTAINER`, the container of 34fb51b8a0312e82), the
//! program it is for, translated with the switch off as before.
//!
//! Here, not in `src/emit/gi_fill.rs`: that file is among the translator's sources, and a test
//! there would change the key of every kept translation.

use csr_translator::emit::gi_fill;
use csr_translator::gfx10::{self, Fields, Instruction, Operand};

const S_NOP: u32 = 0xBF80_0000;
const S_ENDPGM: u32 = 0xBF81_0000;

/// A stand-in for the program: `s_nop` up to its end, the replaced instructions in their
/// places.
fn stand_in() -> Vec<u8> {
    let mut words = vec![S_NOP; gi_fill::LEN / 4];
    *words.last_mut().unwrap() = S_ENDPGM;
    for (at, replaced) in gi_fill::replaced() {
        words[at / 4..at / 4 + replaced.len()].copy_from_slice(&replaced);
    }
    words.into_iter().flat_map(u32::to_le_bytes).collect()
}

fn added(code: &[u8]) -> Vec<Instruction> {
    gfx10::decode(code).expect("the patched program decodes").into_iter().filter(|i| i.offset >= gi_fill::LEN).collect()
}

fn branch_target(i: &Instruction) -> usize {
    (i.offset as i64 + 4 + 4 * i64::from(i.words[0] as u16 as i16)) as usize
}

/// The registers an instruction writes: (scalar, code) or (vector, reg).
fn writes(i: &Instruction) -> Vec<(bool, u16)> {
    let range = |op: &Operand| match *op {
        Operand::Scalar { code, dwords } => (0..u16::from(dwords)).map(|k| (true, u16::from(code) + k)).collect(),
        Operand::Vector { reg, dwords } => (0..u16::from(dwords)).map(|k| (false, u16::from(reg) + k)).collect(),
        _ => Vec::new(),
    };
    match i.fields(false) {
        Fields::Valu(v) => v.dst.iter().chain(v.carry.iter()).flat_map(range).collect(),
        Fields::Sop { dst, .. } => dst.iter().flat_map(range).collect(),
        Fields::Smem { data, .. } => data.iter().flat_map(range).collect(),
        Fields::Image { data, .. } => range(&data),
        Fields::Sopp { .. } => Vec::new(),
        other => panic!("{:#x}: unexpected {other:?}", i.offset),
    }
}

#[test]
fn every_added_word_decodes_and_is_reached() {
    let code = gi_fill::patched_unchecked(&stand_in()).expect("the program's length");
    assert_eq!(code.len(), gi_fill::LEN + 4 * gi_fill::program().len());
    let added = added(&code);
    let words: usize = added.iter().map(|i| i.words.len()).sum();
    assert_eq!(words, gi_fill::program().len(), "every added word is in a reached instruction");
    for i in &added {
        assert!(i.name().is_some(), "{:#x}: an unknown opcode", i.offset);
        assert!(!i.text(false).contains('?'), "{:#x}: {}", i.offset, i.text(false));
    }
}

#[test]
fn each_place_jumps_to_its_block_and_each_block_jumps_back() {
    let code = gi_fill::patched_unchecked(&stand_in()).unwrap();
    let all = gfx10::decode(&code).unwrap();
    let at = |offset: usize| all.iter().find(|i| i.offset == offset).unwrap_or_else(|| panic!("{offset:#x}"));
    let mut entries = Vec::new();
    for (place, replaced) in gi_fill::replaced() {
        let jump = at(place);
        assert_eq!(jump.name(), Some("s_branch"), "{place:#x}");
        let to = branch_target(jump);
        assert!(to >= gi_fill::LEN, "{place:#x} jumps into the added code");
        for k in 1..replaced.len() {
            assert_eq!(code[place + 4 * k..place + 4 * k + 4], S_NOP.to_le_bytes(), "{place:#x}: s_nop after the jump");
        }
        entries.push((place, replaced.len(), to));
    }
    // Each block's last instruction jumps back past the replaced one, and the replaced words
    // run in the block (first or last).
    let added = added(&code);
    let ends: Vec<&Instruction> = added
        .iter()
        .filter(|i| i.name() == Some("s_branch") && branch_target(i) < gi_fill::LEN)
        .collect();
    assert_eq!(ends.len(), 4);
    for (k, &(place, len, entry)) in entries.iter().enumerate() {
        assert_eq!(branch_target(ends[k]), place + 4 * len, "block {k}");
        assert!(ends[k].offset > entry);
        let block: Vec<&Instruction> =
            added.iter().filter(|i| i.offset >= entry && i.offset <= ends[k].offset).collect();
        let replaced = &gi_fill::replaced()[k].1;
        assert!(block.iter().any(|i| &i.words == replaced), "block {k} runs the replaced instruction");
    }
}

/// Only the registers the program never names, the outputs of the fix, VCC and EXEC (both
/// given back), and what the replaced instructions write.
#[test]
fn the_added_code_writes_only_its_own_registers_and_the_fixed_outputs() {
    let code = gi_fill::patched_unchecked(&stand_in()).unwrap();
    // diffuse (v20-v22), history (v36), tone-mapped specular (v13-v15), half-size colour
    // (v0, v1, v15), and v24 (the replaced `v_mov_b32 v24, s41`)
    let vector_out = [0u16, 1, 13, 14, 15, 20, 21, 22, 24, 36];
    for i in added(&code) {
        for (scalar, r) in writes(&i) {
            let ok = if scalar {
                (77..=87).contains(&r) || (96..=105).contains(&r) || r == 106 || r == 126 || (8..=15).contains(&r)
            } else {
                (100..=206).contains(&r) || vector_out.contains(&r)
            };
            assert!(ok, "{:#x}: {} writes {}{r}", i.offset, i.text(false), if scalar { "s" } else { "v" });
        }
    }
}

/// The encodings read back as meant, beside the program's own forms of them.
#[test]
fn the_added_code_reads_as_written() {
    let code = gi_fill::patched_unchecked(&stand_in()).unwrap();
    let text: Vec<String> = added(&code).iter().map(|i| i.text(false)).collect();
    for want in [
        "s_mov_b32 s105, vcc_lo",
        "v_cmpx_gt_f32 exec_lo, 0.5, v40",
        "v_cmpx_ge_i32 exec_lo, 5, v37",
        "s_buffer_load_dwordx4 s[100:103], s[60:63], 0x000010",
        "s_buffer_load_dwordx8 s[80:87], s[56:59], 0x000008",
        "s_buffer_load_dwordx2 s[100:101], s[56:59], 0x00004c",
        "s_load_dwordx4 s[100:103], s[72:73], 0x000360",
        "s_buffer_load_dwordx8 s[80:87], s[100:103], 0x0001a0",
        "s_load_dwordx8 s[80:87], s[4:5], 0x000ac0",
        "image_load v166, v[164:165], s[80:87] dim:SQ_RSRC_IMG_2D unorm",
        "image_load v186, v[164:165], s[80:87] dmask:0x2 dim:SQ_RSRC_IMG_2D unorm",
        "image_load v[191:193], v[164:165], s[80:87] dmask:0x7 dim:SQ_RSRC_IMG_2D unorm",
        "s_movk_i32 s96, 0x0092",
        "s_mov_b32 s97, lit(0x00c00000)",
        "s_brev_b32 s98, 40",
        "image_sample_lz v[177:178], v[167:168], s[80:87], s[96:99] dmask:0x3 dim:SQ_RSRC_IMG_2D",
        "v_cmpx_nge_f32 exec_lo, v139, v175",
        "v_cmp_ge_f32 s101, lit(0x368637be), v185",
        "v_cndmask_b32 v155, v155, 1, vcc_lo",
        "v_cndmask_b32 v156, 1, v156, vcc_lo",
        "v_lshl_or_b32 v191, v192, 8, v191",
        "v_bfe_u32 v193, v191, 12, 12",
        "v_fma_f32 v192, lit(0x3a000801), v192, -1.0",
        "v_sub_f32 v194, 1.0, abs(v192)",
        "v_max_f32 v195, -v194, -v194 clamp",
        "v_cndmask_b32 v196, v195, -v195, vcc_lo",
        "v_cmpx_eq_u32 exec_lo, v190, v15",
        "v_cmpx_le_f32 exec_lo, lit(0x3f59999a), v198",
        "v_mul_f32 v189, s74, v199",
        "v_cmpx_lg_f32 exec_lo, 0, v181",
        "v_sub_f32 v182, abs(v181), v169",
        "v_cmpx_le_u32 exec_lo, 3, v185",
        "v_cmp_gt_f32 s101, 1.0, abs(v160)",
        "v_cndmask_b32 v162, 1.0, v40, s101",
        "s_buffer_load_dword s100, s[64:67], null",
        "v_mov_b32 v36, 9",
        "v_cos_f32 v161, v160",
        "s_mov_b32 exec_lo, s21",
        "s_mov_b32 exec_lo, s9",
        "v_mov_b32 v24, s41",
        "s_load_dwordx8 s[8:15], s[72:73], 0x000100",
    ] {
        assert!(text.iter().any(|t| t == want), "no `{want}` in the added code");
    }
}

#[test]
fn off_by_default() {
    if std::env::var_os("LARP_GI_DISOCCLUSION_FIX").is_none() {
        assert!(!gi_fill::on());
    }
}

/// The title's program (given its container): the fix is for it, and with the switch off its
/// code and translation are the program's own.
#[test]
fn the_title_program_is_the_one_and_off_changes_nothing() {
    let Some(path) = std::env::var_os("LARP_GI_FILL_CONTAINER") else {
        eprintln!("LARP_GI_FILL_CONTAINER not set: skipped");
        return;
    };
    let bytes = std::fs::read(path).expect("the container");
    let c = csr_translator::Container::parse(&bytes).unwrap();
    let dxil = c.part(csr_translator::FourCC::DXIL).expect("DXIL part");
    let programs = csr_translator::native_programs(dxil.data).unwrap();
    let n = &programs[0];
    let fnv = n.code.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &b| (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3));
    assert!(gi_fill::applies(&n.code), "length {} FNV-1a {fnv:#018x}", n.code.len());
    let patched = gi_fill::patched(&n.code).unwrap();
    let all = gfx10::decode(&patched).unwrap();
    assert!(all.iter().all(|i| i.name().is_some()));
    if !gi_fill::on() {
        assert_eq!(n.patched_code(), n.code);
        csr_translator::emit::translate(&bytes).expect("translates");
    }
}
