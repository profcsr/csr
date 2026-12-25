//! `LARP_JOB_RING` (off by default; port of Clancy v2.0.1 `CLANCY_TITLE_JOB_RING`, 3448de1b,
//! GPL-3.0): the title takes a place in its ring of job dependencies (`+0x55AE4B0`, called by
//! the put of every job node) by moving the ring's cursor one on with `lock cmpxchg`, the next
//! place found as `(cursor + 1) % size` with a 32-bit `div` inside the exchange's loop, twice in
//! the function (its first try and its tries after a taken place). A `div` costs tens of cycles
//! on older processors, and the loop is the ring's busiest. Here each `div` is code of ours:
//! `cursor + 1` below the size is itself, equal to it is 0, and anything else (a cursor past the
//! size, a size of 0) is the title's `div`. A size of 0 faults there as in the title's code only
//! because the cursor is read as 16 bits (`movzx`): `cursor + 1` is never 0, so it is never
//! below a size of 0. EDX (the place) and EAX (the quotient) are as the `div` leaves them; the
//! flags, which the `div` leaves undefined, are written again by the exchange that follows
//! before anything reads them.
//!
//! Both places are compared byte for byte with the code read in the executable first (build
//! 1.0.2.1) and both are written or neither; a difference leaves the code as it is, with a line
//! in the log.

use std::sync::atomic::{AtomicU64, Ordering};

const RETAIL: &str = "b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93";

/// The two divisions: where, the bytes (`xor edx, edx; lea eax, [x+1]; div esi`) and the register
/// `x` holds the cursor in (its number in ModRM).
const SITES: [(usize, &[u8], u8); 2] = [
    (0x55A_E4C9, &[0x31, 0xD2, 0x41, 0x8D, 0x40, 0x01, 0xF7, 0xF6], 8), // x = r8d
    (0x55A_E562, &[0x31, 0xD2, 0x8D, 0x41, 0x01, 0xF7, 0xF6], 1),       // x = ecx
];
/// What follows each: `mov eax, x` (EAX written before it is read) and the exchange.
const AFTER: [(usize, &[u8]); 2] =
    [(0x55A_E4D1, &[0x44, 0x89, 0xC0, 0x66, 0xF0, 0x0F, 0xB1]), (0x55A_E569, &[0x89, 0xC8, 0x66, 0xF0, 0x0F, 0xB1])];

static PLACED: AtomicU64 = AtomicU64::new(0);

/// `lea edx, [x+1]`.
fn lea_next(x: u8) -> Vec<u8> {
    let modrm = 0x50 | (x & 7);
    if x >= 8 { vec![0x41, 0x8D, modrm, 0x01] } else { vec![0x8D, modrm, 0x01] }
}

/// The code put in place of the division for the cursor in `x`, at `at`, going on at `back`:
/// ```text
///       lea edx, [x+1]
///       xor eax, eax        ; the quotient below the size
///       cmp edx, esi
///       jb back
///       jne divide
///       inc eax             ; equal: quotient 1, place 0
///       xor edx, edx
///       jmp back
/// divide:
///       mov eax, edx
///       xor edx, edx
///       div esi
/// back: jmp <back>
/// ```
fn stub(x: u8, at: usize, back: usize) -> Vec<u8> {
    let mut c = lea_next(x);
    c.extend([0x31, 0xC0, 0x39, 0xF2]); // xor eax, eax; cmp edx, esi
    let jb = c.len();
    c.extend([0x72, 0x00, 0x75, 0x00]); // jb back; jne divide
    c.extend([0xFF, 0xC0, 0x31, 0xD2, 0xEB, 0x00]); // inc eax; xor edx, edx; jmp back
    let jmp = c.len() - 2;
    let divide = c.len();
    c.extend([0x89, 0xD0, 0x31, 0xD2, 0xF7, 0xF6]); // mov eax, edx; xor edx, edx; div esi
    let out = c.len();
    let d = i32::try_from(back as i64 - (at + out + 5) as i64).unwrap_or(0);
    c.push(0xE9);
    c.extend(d.to_le_bytes());
    c[jb + 1] = (out - (jb + 2)) as u8;
    c[jb + 3] = (divide - (jb + 4)) as u8;
    c[jmp + 1] = (out - (jmp + 2)) as u8;
    c
}

fn holds(base: usize, rva: usize, bytes: &[u8]) -> bool {
    // SAFETY: inside the mapped image (code).
    unsafe { std::slice::from_raw_parts((base + rva) as *const u8, bytes.len()) == bytes }
}

/// Places both divisions' stubs if `LARP_JOB_RING` is on and the image is build 1.0.2.1 with
/// the code read. Call before the title runs, after the other hooks of its code.
pub fn install(hash: &str, base: usize) {
    if !crate::switch::on("LARP_JOB_RING") {
        return;
    }
    if hash != RETAIL {
        tracing::warn!("LARP_JOB_RING: only for build 1.0.2.1; not placed");
        return;
    }
    for (rva, bytes) in SITES.iter().map(|&(r, b, _)| (r, b)).chain(AFTER) {
        if !holds(base, rva, bytes) {
            tracing::warn!("LARP_JOB_RING: title+{rva:#x} is not the code read; not placed");
            return;
        }
    }
    let mut placed: Vec<(usize, &[u8])> = Vec::new();
    for &(rva, old, x) in &SITES {
        let back = base + rva + old.len();
        // SAFETY: whole instructions compared above, entered only at their first (the loops go
        // back to the read of the cursor before them); no title code runs yet.
        match unsafe { crate::loader::jump_stub(base + rva, old, |at| stub(x, at, back)) } {
            Ok(_) => placed.push((rva, old)),
            Err(e) => {
                for (rva, old) in placed {
                    // SAFETY: the jump just written over `old`, given back.
                    let mut now = vec![0u8; old.len()];
                    unsafe { std::ptr::copy_nonoverlapping((base + rva) as *const u8, now.as_mut_ptr(), old.len()) };
                    let _ = unsafe { crate::loader::patch(base + rva, &now, old) };
                }
                tracing::warn!("LARP_JOB_RING: title+{rva:#x}: {e}; neither placed");
                return;
            }
        }
    }
    PLACED.store(2, Ordering::Relaxed);
    tracing::info!("LARP_JOB_RING: the job ring's two divisions by the size are compares in the title's put (title+0x55AE4C9, +0x55AE562)");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_stub_is_whole_and_goes_back_once() {
        for &(rva, old, x) in &SITES {
            let at = 0x7FF0_0000_0000usize;
            let back = at - 0x1000 + rva % 0x100 + old.len();
            let code = stub(x, at, back);
            let all: Vec<iced_x86::Instruction> = iced_x86::Decoder::with_ip(64, &code, at as u64, 0).into_iter().collect();
            assert_eq!(all.iter().map(|i| i.len()).sum::<usize>(), code.len());
            let out: Vec<u64> = all.iter().filter(|i| i.is_jmp_near()).map(|i| i.near_branch_target()).collect();
            assert_eq!(out, [back as u64]);
            for i in all.iter().filter(|i| i.is_jcc_short() || i.is_jmp_short()) {
                assert!((at as u64..(at + code.len()) as u64).contains(&i.near_branch_target()), "{:#x}", i.ip());
            }
        }
    }

    #[test]
    fn the_sites_are_the_divisions_and_what_follows() {
        for &(_, old, _) in &SITES {
            assert!(old.len() >= 5);
            assert_eq!(&old[old.len() - 2..], &[0xF7, 0xF6]);
        }
    }
}
