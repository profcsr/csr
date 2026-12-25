//! Hair that glows in the sun at the title's own lowest `rt_local_shadows` (`LARP_HAIR_SHADOW_FIX=1`, off by default: the title as it is).
//!
//! The sun's tiled shadows send a tile to the four hair programs (`CS_ShadowRenderTiledMiscHair*`) only when the tile classifier gives it bit
//! 0x8000, which it does only inside a box of type 4 in the list the processor hands it. The only such box is the one the strand-hair submit
//! (+0x3b0180) adds around a character's hair (+0x3b14b9) when bit 28 of the hair's draw flags is set; that bit is made at +0x3b10a5 from three
//! bytes that the start sets only when `rt_local_shadows` is above its lowest. There no hair box is made, the hair's tiles go through
//! `CS_ShadowRenderTiledMiscAlpha`, and hair lit by the sun from behind or beside glows through its whole volume. With the fix bit 28 is set
//! whatever those bytes say; they stay as the title made them, so the local lights' ray-traced shadows (which they also turn on) are as they
//! were. The box list is bounded by the title (+0x516e2d0 drops a box when it is full). A picture change against the title's lowest: opt-in.
//!
//! From larp 155x (`apps/larp/src/hair.rs`, GPL-3.0-or-later), a port of larp-more-better v0.6.0 (source 58cf4da, `LARP_HAIR_TILE_SHADOWS`,
//! LMB issue #12); also in Fidelity hustler-5.

/// `cmp byte [rip+..], 0 ; je ; mov cl, [..] ; or cl, [..] ; mov eax, [rbp-10h] ; movzx ecx, cl ; and ecx, 1 ; shl ecx, 1Ch ; jmp +5`: bit 28
/// of the hair's draw flags from the three bytes. Both ways meet at +0x3b10cd.
const AT: usize = 0x3b_10a5;
const TITLES: [u8; 35] = [
    0x80, 0x3d, 0x34, 0x9a, 0x9c, 0x08, 0x00, 0x74, 0x1a, 0x8a, 0x0d, 0x75, 0x8b, 0x9a, 0x08, 0x0a, 0x0d, 0x6e, 0x8b, 0x9a, 0x08, 0x8b, 0x45, 0xf0, 0x0f, 0xb6,
    0xc9, 0x83, 0xe1, 0x01, 0xc1, 0xe1, 0x1c, 0xeb, 0x05,
];
/// `mov eax, [rbp-10h] ; mov ecx, 10000000h ; jmp +3b10cd ; nop5`, over the first three whole instructions (15 bytes); the rest is never reached.
const OURS: [u8; 15] = [0x8b, 0x45, 0xf0, 0xb9, 0x00, 0x00, 0x00, 0x10, 0xeb, 0x1e, 0x0f, 0x1f, 0x44, 0x00, 0x00];

fn asked(value: Option<&str>) -> bool {
    value.is_some_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "on" | "true" | "yes"))
}

/// # Safety
/// See [`super::install`].
pub(super) unsafe fn install(base: usize) {
    if !asked(std::env::var("LARP_HAIR_SHADOW_FIX").ok().as_deref()) {
        return;
    }
    // SAFETY: by contract; the whole block is compared first, and the bytes written are whole instructions ending in a jump to where it ends.
    let done = unsafe {
        if std::slice::from_raw_parts((base + AT) as *const u8, TITLES.len()) != TITLES {
            Err("the title's bytes are others".to_owned())
        } else {
            super::change(base, AT, &TITLES[..OURS.len()], &OURS, "the hair's shadows")
        }
    };
    match done {
        Ok(()) => tracing::info!("the engine: hair goes through the hair tile shadows whatever rt_local_shadows is (LARP_HAIR_SHADOW_FIX=1)"),
        Err(why) => tracing::warn!("the engine: the hair shadow fix is left out: {why}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_jump_lands_where_the_block_ends() {
        assert_eq!(OURS[8], 0xeb);
        assert_eq!(AT + 10 + OURS[9] as usize, 0x3b_10cd);
        assert_eq!(TITLES[33], 0xeb);
        assert_eq!(AT + TITLES.len() + TITLES[34] as usize, 0x3b_10cd);
    }

    #[test]
    fn the_bytes_replaced_are_whole_instructions() {
        assert_eq!(&TITLES[..2], &[0x80, 0x3d]);
        assert_eq!(TITLES[7], 0x74);
        assert_eq!(&TITLES[9..11], &[0x8a, 0x0d]);
        assert_eq!(OURS.len(), 7 + 2 + 6);
        assert_eq!((OURS[3], u32::from_le_bytes(OURS[4..8].try_into().unwrap())), (0xb9, 1 << 28));
    }

    #[test]
    fn it_is_off_unless_asked_for() {
        for (value, on) in [(None, false), (Some("0"), false), (Some(" 1 "), true), (Some("ON"), true)] {
            assert_eq!(asked(value), on, "{value:?}");
        }
    }
}
