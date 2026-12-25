//! `LARP_RT_SHADOW_DENOISE_FIX=1` (`csr_translator::emit::by_hash`, `RT_SHADOW_DENOISE`): the
//! title's two local-light shadow denoisers (their containers at
//! `LARP_RT_SHADOW_DENOISE_CONTAINERS`, separated by `;`) are the code the fix was written for,
//! the fix changes only its words there, and the programs translate with it (and the DXIL
//! validator, when there is one, takes them). A test binary of its own: the switch is read once
//! per process.

use csr_translator::emit;

/// The words the fix replaces in each program's code as shipped: (its last add's place, the
/// tail's place), the add `v_add_f32 v5, v11, v0` and four `s_code_end` words of padding.
const PLACES: [(usize, usize); 2] = [(0x2418, 0x24bc), (0x23e0, 0x2484)];
const ADD: u32 = 0x060A_010B;
const CODE_END: u32 = 0xBF9F_0000;

fn word(code: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(code[at..at + 4].try_into().unwrap())
}

#[test]
fn the_fix_changes_only_its_words_and_translates() {
    let Some(paths) = std::env::var("LARP_RT_SHADOW_DENOISE_CONTAINERS").ok() else {
        eprintln!("LARP_RT_SHADOW_DENOISE_CONTAINERS not set: skipped");
        return;
    };
    // SAFETY: the only test of this binary, before anything reads the variable.
    unsafe { std::env::set_var("LARP_RT_SHADOW_DENOISE_FIX", "1") };
    // as the layer translates on the user's RX 6700 XT (the offline audit's host)
    emit::set_host_amd(true);
    emit::set_host_rdna2(true);
    emit::set_host_amd_arch(emit::amd_arch_of(0x73df));
    emit::set_host_nvidia(false);
    emit::set_host_max_wave(64);
    let mut seen = 0;
    for path in paths.split(';').filter(|p| !p.is_empty()) {
        let bytes = std::fs::read(path).expect("the container");
        let c = csr_translator::Container::parse(&bytes).unwrap();
        let dxil = c.part(csr_translator::FourCC::DXIL).expect("DXIL part");
        let n = csr_translator::native_programs(dxil.data).unwrap().remove(0);
        let (add_at, tail) = *PLACES
            .iter()
            .find(|&&(at, tail)| word(&n.code, at) == ADD && (0..4).all(|k| word(&n.code, tail + 4 * k) == CODE_END))
            .expect("one of the two programs, as shipped");
        let patched = n.patched_code();
        assert_eq!(patched.len(), n.code.len());
        let changed: Vec<usize> = (0..n.code.len() / 4).map(|w| 4 * w).filter(|&at| word(&patched, at) != word(&n.code, at)).collect();
        assert_eq!(changed, [add_at, tail, tail + 4, tail + 8, tail + 12]);
        let mut s = emit::translate(&bytes).expect("translates with the fix");
        eprintln!("{path}: dxil {} bytes", s.dxil.len());
        match emit::validator::Validator::load(emit::validator::Validator::default_path().as_deref()) {
            Ok(mut v) => v.validate(&mut s.dxil).expect("the DXIL validator takes it"),
            Err(e) => eprintln!("no DXIL validator ({e}): not validated"),
        }
        seen += 1;
    }
    assert_eq!(seen, 2, "both programs");
}
