//! `LARP_SHADOW_ATLAS_LAYOUT=1` (`csr_translator::emit::by_hash`, `SHADOW_ATLAS` and
//! `SHADOW_ATLAS_LAYOUT`) against the title's nine programs of the local RT shadows' atlas: their
//! containers in a file of collected programs (`csr-pack --only <hashes> --collect <file>`) at
//! `LARP_REFLECTION_CONTAINERS`. The two writers the code rules change change only where the
//! rules say, from the title's instructions named here; in the seven the lowering takes, every read
//! of the atlas's class (`v_bfe_u32 c, b, 6, 2`) has its value read (`v_and_b32 v, 63, b`) beside it
//! and the other way round, and each has a store or a read the lowering rewrites; all nine
//! translate with the switch (and the DXIL validator, when there is one, takes them). A test binary
//! of its own: the switch is read once per process. Without the file: skipped.

use csr_translator::gfx10::{self, Fields, Operand};
use csr_translator::emit;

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

/// The seven the lowering takes (`by_hash::SHADOW_ATLAS_LAYOUT`) and the two the code rules change.
const LOWERED: [u64; 7] =
    [0x002e_93a6_cc2a_a355, 0x07c9_3bfb_77fe_cebb, 0x0e64_f14f_ae06_0d04, 0x96cc_b14e_f981_fd85, 0xdbdb_f362_9872_7135, 0xb1eb_5db3_61c1_0621, 0xc078_2359_1d4c_66c0];
const REPLACED: [u64; 2] = [0xeb9a_057a_81d1_8c42, 0xe6ac_855a_4cdd_b16d];

/// What the title's code has where the code rules change it, and what they put there: (program,
/// stretch start, the title's instructions, the rules').
const TITLE: &[(u64, usize, &[&str], &[&str])] = &[
    (
        0xeb9a_057a_81d1_8c42,
        0x60dc,
        &["s_mov_b64 s[6:7], exec", "v_fma_f32 v5, lit(0x427c0000), v5, 0.5", "v_cvt_u32_f32 v5, v5"],
        &["v_fma_f32 v5, lit(0x427c0000), v5, 0.5", "v_cvt_u32_f32 v5, v5", "v_lshlrev_b32 v5, 2, v5"],
    ),
    (0xeb9a_057a_81d1_8c42, 0x6318, &["s_mov_b64 exec, s[6:7]"], &["s_mov_b64 exec, s[36:37]"]),
    (
        0xe6ac_855a_4cdd_b16d,
        0x6cd4,
        &["s_and_b32 s0, s80, exec_lo", "s_mov_b32 s36, exec_lo", "s_and_b32 s39, exec_lo, s0", "v_fma_f32 v9, lit(0x427c0000), v9, 0.5", "v_cvt_u32_f32 v5, v9"],
        &["s_and_b32 s39, s80, exec_lo", "s_mov_b32 s36, exec_lo", "v_fma_f32 v9, lit(0x427c0000), v9, 0.5", "v_cvt_u32_f32 v5, v9", "v_lshlrev_b32 v5, 2, v5"],
    ),
    (0xe6ac_855a_4cdd_b16d, 0x6f94, &["v_lshl_or_b32 v6, v7, 6, v6"], &["v_lshl_or_b32 v6, v6, 2, v7"]),
];

fn inline(code: u8) -> Option<u32> {
    match code {
        128..=192 => Some(u32::from(code) - 128),
        240 => Some(0.5f32.to_bits()),
        _ => None,
    }
}

/// The value `v_and_b32 v, 63, b` reads (`b`), the class `v_bfe_u32 c, b, 6, 2` reads, and the store
/// `v_lshl_or_b32 d, c, 6, x` with its `x`.
fn masked(i: &gfx10::Instruction) -> Option<u16> {
    let Fields::Valu(v) = i.fields(true) else { return None };
    (i.name() == Some("v_and_b32")).then_some(())?;
    match (v.src.first(), v.src.get(1)) {
        (Some(&Operand::Const(k)), Some(&Operand::Vector { reg, .. })) if inline(k) == Some(63) => Some(u16::from(reg)),
        _ => None,
    }
}

fn classed(i: &gfx10::Instruction) -> Option<u16> {
    let Fields::Valu(v) = i.fields(true) else { return None };
    (i.name() == Some("v_bfe_u32")).then_some(())?;
    match (v.src.first(), v.src.get(1), v.src.get(2)) {
        (Some(&Operand::Vector { reg, .. }), Some(&Operand::Const(o)), Some(&Operand::Const(w))) if inline(o) == Some(6) && inline(w) == Some(2) => Some(u16::from(reg)),
        _ => None,
    }
}

fn packed(i: &gfx10::Instruction) -> Option<u16> {
    let Fields::Valu(v) = i.fields(true) else { return None };
    (i.name() == Some("v_lshl_or_b32")).then_some(())?;
    match (v.src.get(1), v.src.get(2)) {
        (Some(&Operand::Const(s)), Some(&Operand::Vector { reg, .. })) if inline(s) == Some(6) => Some(u16::from(reg)),
        _ => None,
    }
}

/// Whether the VGPR `reg` read by instruction `at` was last written, in the code's order, by
/// `v_cvt_u32_f32` of what `v_fma_f32 63.0, x, 0.5` wrote.
fn quantized(insts: &[gfx10::Instruction], at: usize, reg: u16) -> bool {
    let writer = |before: usize, reg: u16| insts[..before].iter().rposition(|i| i.writes_vgpr(reg));
    let Some(c) = writer(at, reg) else { return false };
    let Fields::Valu(cv) = insts[c].fields(true) else { return false };
    if insts[c].name() != Some("v_cvt_u32_f32") {
        return false;
    }
    let Some(&Operand::Vector { reg: from, .. }) = cv.src.first() else { return false };
    let Some(f) = writer(c, u16::from(from)) else { return false };
    let Fields::Valu(fv) = insts[f].fields(true) else { return false };
    let lit63 = |o: Option<&Operand>| matches!(o, Some(&Operand::Literal(b)) if b == 63.0f32.to_bits());
    insts[f].name() == Some("v_fma_f32") && (lit63(fv.src.first()) || lit63(fv.src.get(1))) && matches!(fv.src.get(2), Some(&Operand::Const(240)))
}

trait Writes {
    fn writes_vgpr(&self, reg: u16) -> bool;
}

impl Writes for gfx10::Instruction {
    fn writes_vgpr(&self, reg: u16) -> bool {
        match self.fields(true) {
            Fields::Valu(v) => v.dst.iter().any(|d| matches!(d, Operand::Vector { reg: r, .. } if u16::from(*r) == reg)),
            _ => false,
        }
    }
}

#[test]
fn all_nine_take_the_one_layout() {
    let Some(path) = std::env::var_os("LARP_REFLECTION_CONTAINERS") else {
        eprintln!("LARP_REFLECTION_CONTAINERS not set: skipped");
        return;
    };
    // SAFETY: the only test of this binary, before anything reads the variable.
    unsafe { std::env::set_var("LARP_SHADOW_ATLAS_LAYOUT", "1") };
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
    let mut seen = Vec::new();
    for container in collected(&data) {
        let h = hash(container);
        if !LOWERED.contains(&h) && !REPLACED.contains(&h) {
            continue;
        }
        let c = csr_translator::Container::parse(container).unwrap();
        let dxil = c.part(csr_translator::FourCC::DXIL).expect("DXIL part");
        let n = csr_translator::native_programs(dxil.data).unwrap().remove(0);
        let insts = gfx10::decode(&n.code).expect("decodes");
        let patched = n.patched_code();
        let after = gfx10::decode(&patched).expect("decodes");
        let changed: Vec<usize> = (0..n.code.len() / 4).map(|w| 4 * w).filter(|&at| n.code[at..at + 4] != patched[at..at + 4]).collect();
        let texts = |list: &[gfx10::Instruction], from: usize, to: usize| -> Vec<String> {
            list.iter().filter(|i| i.offset < to && i.offset + 4 * i.words.len() > from).map(|i| i.text(true)).collect()
        };
        if REPLACED.contains(&h) {
            let mine: Vec<_> = TITLE.iter().filter(|e| e.0 == h).collect();
            let mut covered = 0;
            for e in &mine {
                let to = e.1 + 4 * e.3.iter().map(|_| 1).sum::<usize>().max(1);
                let span = changed.iter().filter(|&&at| at >= e.1 && at < e.1 + 0x20).count();
                assert!(span > 0, "{h:016x} at {:#x}: no change", e.1);
                let end = changed.iter().copied().filter(|&at| at >= e.1 && at < e.1 + 0x20).max().unwrap() + 4;
                let _ = to;
                assert_eq!(texts(&insts, e.1, end), e.2.to_vec(), "{h:016x} at {:#x}: the title's code", e.1);
                assert_eq!(texts(&after, e.1, end), e.3.to_vec(), "{h:016x} at {:#x}: the rules' code", e.1);
                covered += span;
            }
            assert_eq!(covered, changed.len(), "{h:016x}: nothing else changes");
        } else {
            assert!(changed.is_empty(), "{h:016x}: no code rule");
            let (mut reads, mut stores, mut lone) = (0, 0, Vec::new());
            for (k, i) in insts.iter().enumerate() {
                if let Some(b) = masked(i) {
                    match insts.get(k + 1).and_then(classed) {
                        Some(b2) if b2 == b => reads += 1,
                        _ => {
                            lone.push(format!("{:#x} {}", i.offset, i.text(true)));
                            if std::env::var_os("LARP_ATLAS_DUMP").is_some() {
                                for j in insts.iter().take(k + 3).skip(k.saturating_sub(12)) {
                                    eprintln!("  {h:016x} {:#x} {}", j.offset, j.text(true));
                                }
                            }
                        }
                    }
                }
                if let Some(b) = classed(i)
                    && k.checked_sub(1).and_then(|p| masked(&insts[p])) != Some(b)
                {
                    lone.push(format!("{:#x} {}", i.offset, i.text(true)));
                }
                if let Some(x) = packed(i)
                    && quantized(&insts, k, x)
                {
                    stores += 1;
                }
            }
            eprintln!("{h:016x}: {reads} reads, {stores} stores, unpaired {lone:?}");
            assert!(lone.iter().all(|l| !l.contains("v_bfe_u32")), "{h:016x}: a class read without its value read: {lone:?}");
            assert!(reads + stores > 0, "{h:016x}: nothing of the atlas");
        }
        let mut s = emit::translate(container).unwrap_or_else(|e| panic!("{h:016x} translates: {e}"));
        match emit::validator::Validator::load(emit::validator::Validator::default_path().as_deref()) {
            Ok(mut v) => v.validate(&mut s.dxil).unwrap_or_else(|e| panic!("{h:016x}: the DXIL validator: {e}")),
            Err(e) => eprintln!("no DXIL validator ({e}): not validated"),
        }
        seen.push(h);
    }
    seen.sort_unstable();
    let mut all: Vec<u64> = LOWERED.iter().chain(&REPLACED).copied().collect();
    all.sort_unstable();
    assert_eq!(seen, all, "all nine in the file");

}
