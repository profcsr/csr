//! Glass seen with the camera under water keeps the scene copy behind it (`LARP_UNDERWATER_GLASS`, off by default as in larp: it changes
//! the picture, to be compared with console footage first; `1` places it).
//!
//! With the camera under water the title draws glass (windows, windshields) again after its water, and the pass's set-up binds the
//! quarter-size scene copy it made for that pass, then tests the pass type (`mov eax, esi; or eax, 0x20; cmp eax, 0x2B`, for 0xB and
//! 0x2B) and binds its black default over the copy, so glass leaves black behind where its alpha is 1. The replacement (`lea eax,
//! [rsi-0xB]; and al, 0xDF; or al, dil`, as long, writing only eax and leaving the flags for the `je` after it) also reads the set-up's
//! flag asking for the copy (dil, its 4th argument, which only that pass sets) and keeps the copy bound when it is set; without the flag
//! the `je` is taken for exactly the pass types the title's test takes it for.
//!
//! All or none: the eight bytes and the code around them that the replacement relies on (where esi and edi get the pass type and the
//! flag, the `je` and the call after it) are compared before anything is written; another build or a patch there first leaves the title
//! as it is, said in the log. Placed after upstream's patches.
//!
//! Lineage: PengVIn 0.3.0 (`apps/pengvin/src/glass_scene.rs`, its #2158), ported to larp (`apps/larp/src/hooks.rs` `underwater_glass`,
//! with this test); the same bytes are Coroq's (`hooks/water_glass.rs`) as carried by Fidelity and SHADDER v12.0 (`apps/larp/src/
//! glass.rs`, by shadder6), whose checks of the code around them are taken here. All GPL-3.0-or-later.

/// The supported build (BLAKE3 of its executable).
const BUILD: &str = crate::tables::BUILD;
/// The pass type's test, before `je` to the black default.
const TEST: usize = 0x20_5046;
/// `mov eax, esi; or eax, 0x20; cmp eax, 0x2B`.
const BLACK: [u8; 8] = [0x89, 0xF0, 0x83, 0xC8, 0x20, 0x83, 0xF8, 0x2B];
/// `lea eax, [rsi-0xB]; and al, 0xDF; or al, dil`.
const SCENE: [u8; 8] = [0x8D, 0x46, 0xF5, 0x24, 0xDF, 0x40, 0x08, 0xF8];
/// The code the replacement relies on: `mov esi, edx` (the pass type), `mov edi, r9d; mov ebp, r8d` (the flag), and after the test
/// `je ...; mov ecx, ebp; mov edx, edi; mov r8d, ebx`.
const AROUND: [(usize, &[u8]); 3] = [
    (0x20_4CC0, &[0x89, 0xD6]),
    (0x20_4CD8, &[0x44, 0x89, 0xCF, 0x44, 0x89, 0xC5]),
    (0x20_504E, &[0x0F, 0x84, 0xEA, 0x02, 0x00, 0x00, 0x89, 0xE9, 0x89, 0xFA, 0x41, 0x89, 0xD8]),
];

/// Whether `LARP_UNDERWATER_GLASS` asks for the patch (off unless an on word).
fn wanted() -> bool {
    crate::switch::asked("LARP_UNDERWATER_GLASS") == Some(true)
}

/// Whether the code around the test is as [`AROUND`] says, `read` giving `len` bytes at an address of the title or `None`.
fn around_fits(base: usize, read: impl Fn(usize, usize) -> Option<Vec<u8>>) -> bool {
    AROUND.iter().all(|&(rva, code)| read(base + rva, code.len()).as_deref() == Some(code))
}

/// Places the patch on the supported build when asked.
///
/// # Safety
/// The title of build `hash` is mapped at `base` and none of it runs yet.
pub unsafe fn install(hash: &str, base: usize) {
    if !wanted() {
        return;
    }
    if !hash.eq_ignore_ascii_case(BUILD) {
        tracing::warn!("underwater glass: none for this build (LARP_UNDERWATER_GLASS): glass under water stays as the title draws it");
        return;
    }
    // SAFETY: mapped image code, by contract; read only.
    let read = |at: usize, len: usize| Some(unsafe { std::slice::from_raw_parts(at as *const u8, len) }.to_vec());
    if !around_fits(base, read) {
        tracing::warn!("underwater glass: the code around title+{TEST:#x} differs, not patched (LARP_UNDERWATER_GLASS)");
        return;
    }
    // SAFETY: by contract; three whole instructions no branch lands inside, compared before they are changed, for as many bytes that
    // write only eax and leave the flags for the `je`.
    match unsafe { crate::loader::patch(base + TEST, &BLACK, &SCENE) } {
        Ok(()) => tracing::info!("underwater glass: glass under water keeps the scene copy behind it (title+{TEST:#x}, LARP_UNDERWATER_GLASS)"),
        Err(e) => tracing::warn!("underwater glass: the test at title+{TEST:#x} not patched: {e} (LARP_UNDERWATER_GLASS)"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// larp's test (PengVIn 0.3.0's cases): the title's three instructions and their replacement decode as named, and over every pass
    /// type below 0x100 and both flag values (the rest of edi anything) the replacement takes the `je` (binds the black default) for 0xB
    /// and 0x2B as the title does without the flag, and never with it.
    #[test]
    fn the_underwater_glass_test_keeps_the_copy_only_when_asked() {
        use iced_x86::{Decoder, DecoderOptions, Mnemonic as M, Register as R};
        let shape = |code: &[u8]| -> Vec<(M, R, R, u64)> {
            Decoder::with_ip(64, code, 0x1_4020_5046, DecoderOptions::NONE)
                .into_iter()
                .map(|i| (i.mnemonic(), i.op0_register(), i.op1_register(), i.len() as u64))
                .collect()
        };
        assert_eq!(shape(&BLACK), [(M::Mov, R::EAX, R::ESI, 2), (M::Or, R::EAX, R::None, 3), (M::Cmp, R::EAX, R::None, 3)]);
        assert_eq!(shape(&SCENE), [(M::Lea, R::EAX, R::None, 3), (M::And, R::AL, R::None, 2), (M::Or, R::AL, R::DIL, 3)]);
        // The two tests' zero flag, from the instructions as decoded above.
        let title = |esi: u32| (esi | 0x20) == 0x2B;
        let keep = |esi: u32, edi: u32| ((esi.wrapping_sub(0xB) as u8) & 0xDF) | edi as u8 == 0;
        let defaulted = |je: &dyn Fn(u32) -> bool| (0..0x100).filter(|&pass| je(pass)).collect::<Vec<u32>>();
        assert_eq!(defaulted(&title), [0x0B, 0x2B]);
        for flag in [false, true] {
            let edi = 0xA5A5_A500 | u32::from(flag);
            let got = defaulted(&|pass| keep(pass, edi));
            if flag {
                assert!(got.is_empty(), "with the flag the copy stays bound");
            } else {
                assert_eq!(got, [0x0B, 0x2B], "without the flag, as the title");
            }
        }
    }

    /// The code around: the test is followed by the `je` it feeds, and esi and edi are the registers the set-up keeps the pass type and
    /// the flag in; a change of any byte refuses.
    #[test]
    fn the_code_around_is_compared() {
        use iced_x86::{Decoder, DecoderOptions, Mnemonic as M, Register as R};
        let first = |rva: usize, code: &[u8]| Decoder::with_ip(64, code, 0x1_4000_0000 + rva as u64, DecoderOptions::NONE).decode();
        let [(a, pass), (b, flag), (c, after)] = AROUND;
        assert_eq!((first(a, pass).mnemonic(), first(a, pass).op0_register(), first(a, pass).op1_register()), (M::Mov, R::ESI, R::EDX));
        assert_eq!((first(b, flag).mnemonic(), first(b, flag).op0_register(), first(b, flag).op1_register()), (M::Mov, R::EDI, R::R9D));
        assert_eq!((first(c, after).mnemonic(), c), (M::Je, TEST + BLACK.len()));
        let base = 0x1000_0000;
        let image = |patch: Option<(usize, u8)>| {
            move |at: usize, len: usize| {
                let (rva, code) = AROUND.iter().find(|(rva, code)| at == base + rva && len == code.len())?;
                let mut code = code.to_vec();
                if let Some((p, x)) = patch.filter(|&(p, _)| p >= *rva && p < rva + code.len()) {
                    code[p - rva] ^= x;
                }
                Some(code)
            }
        };
        assert!(around_fits(base, image(None)));
        for &(rva, code) in &AROUND {
            for i in 0..code.len() {
                assert!(!around_fits(base, image(Some((rva + i, 0xff)))), "{rva:#x}+{i}");
            }
        }
    }
}
