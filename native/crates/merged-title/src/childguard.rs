//! A child entity that no longer exists (`LARP_CHILD_GUARD`, on by default; `0` leaves the title
//! as it is). Port of VIctory Bogdy V2.6's child guard; the two sites were disassembled again
//! against this build's image before this was written.
//!
//! The title's composite entity (its children in an array at `+0x170`, their count at `+0x16c`)
//! passes its state on to each child with a virtual call (title+0xdab0ee: `mov rax,[r15]` and
//! `call [rax+0x28]`), and later asks each child what it is (title+0xdab157, then
//! `call [rax+0x90]` at +0xdab162). When the child's first eight bytes are zero (the object is
//! gone and its memory given back or cleared) both read a null vtable and the title faults on
//! address 0x28 or 0x90, which nothing catches.
//!
//! Each site is replaced by a call to a stub of a few instructions:
//! - A child whose first eight bytes are not zero gets what the title did: the first stub loads
//!   the same `rax` and jumps through the same slot with every register and the stack as the
//!   call had them (the method returns to the byte after the call, a no-op padding the rest of
//!   the six bytes); the second sets `edx` as the title did. The only difference is the flags,
//!   which the instructions that follow do not read before the next call (checked against the
//!   disassembly: `mov rax,[rdi]; mov rcx,rdi; call` in the one, a `cmp`/`jne` after a call
//!   in the other).
//! - A child whose first eight bytes are zero is skipped: nothing is called on it and nothing
//!   written to it; the stub returns past the rest of that child's work (the loop test at
//!   +0xdab11f, the next child at +0xdab196). The title would have faulted there.
//!
//! Only on game build b99f876b... with every byte of both sites compared before anything is
//! written. Not part of the warm-manifest identity.

/// The first 16 hex digits of the supported build's BLAKE3 hash.
const KNOWN_BUILD: &str = "b99f876b74d4a77f";

/// `mov rax,[r15]` / `call [rax+0x28]`, in the loop that passes state on.
const PASS_ON: usize = 0x00da_b0ee;
const PASS_ON_OLD: [u8; 6] = [0x49, 0x8b, 0x07, 0xff, 0x50, 0x28];
/// `mov rax,[r15]; test rax,rax; jz skip; jmp [rax+0x28]; skip: add qword [rsp],0x2c; ret`
/// (the skip returns to +0xdab11f, past the copy of the state into the child).
const PASS_ON_STUB: [u8; 17] =
    [0x49, 0x8b, 0x07, 0x48, 0x85, 0xc0, 0x74, 0x03, 0xff, 0x60, 0x28, 0x48, 0x83, 0x04, 0x24, 0x2c, 0xc3];
/// Where the skip lands: the loop's own test.
#[cfg_attr(not(test), allow(dead_code))]
const PASS_ON_SKIP_TO: usize = 0x00da_b11f;

/// `mov edx,0x1d458290`, the first of the three type questions asked of each child (`rdi`).
const ASK: usize = 0x00da_b157;
const ASK_OLD: [u8; 5] = [0xba, 0x90, 0x82, 0x45, 0x1d];
/// `cmp qword [rdi],0; je skip; mov edx,0x1d458290; ret; skip: add qword [rsp],0x3a; ret`
/// (the skip returns to +0xdab196, the next child).
const ASK_STUB: [u8; 18] =
    [0x48, 0x83, 0x3f, 0x00, 0x74, 0x06, 0xba, 0x90, 0x82, 0x45, 0x1d, 0xc3, 0x48, 0x83, 0x04, 0x24, 0x3a, 0xc3];
#[cfg_attr(not(test), allow(dead_code))]
const ASK_SKIP_TO: usize = 0x00da_b196;

/// Where in each stub the skip path begins (its `add qword [rsp],n`).
const PASS_ON_SKIP_AT: usize = 11;
const ASK_SKIP_AT: usize = 12;

/// Skips taken since the start: the pass-on site, the question site (counted by the stubs).
pub(crate) static SKIPS: [std::sync::atomic::AtomicU64; 2] = [const { std::sync::atomic::AtomicU64::new(0) }; 2];

/// `stub` with a count of its skip path put in at `at`: `push r11; mov r11, counter;
/// lock inc qword [r11]; pop r11` (18 bytes). No register is changed (r11 is restored; the push
/// and pop use the stack below the return address, which the stub's own `ret` leaves), the
/// flags are those of the `add` that follows, as before, and the branch over the call keeps its
/// distance (the count sits after the label it jumps to).
fn counted(stub: &[u8], at: usize, counter: usize) -> Vec<u8> {
    let mut out = stub[..at].to_vec();
    out.extend_from_slice(&[0x41, 0x53, 0x49, 0xBB]);
    out.extend_from_slice(&counter.to_le_bytes());
    out.extend_from_slice(&[0xF0, 0x49, 0xFF, 0x03, 0x41, 0x5B]);
    out.extend_from_slice(&stub[at..]);
    out
}

/// Whether `LARP_CHILD_GUARD` leaves the guard on (the default).
fn wanted() -> bool {
    crate::switch::asked("LARP_CHILD_GUARD") != Some(false)
}

/// Places the guard on the supported build.
pub fn install(hash: &str, base: usize) {
    if !wanted() {
        tracing::info!("child guard: off (LARP_CHILD_GUARD=0)");
        return;
    }
    if !hash.to_ascii_lowercase().starts_with(KNOWN_BUILD) {
        return;
    }
    let counter = |n: usize| std::ptr::from_ref(&SKIPS[n]) as usize;
    let pass_on = counted(&PASS_ON_STUB, PASS_ON_SKIP_AT, counter(0));
    let ask = counted(&ASK_STUB, ASK_SKIP_AT, counter(1));
    // SAFETY: the loader compares the bytes of each site against the disassembly before it writes; no
    // title code runs yet; both stubs only read the child and return (and count a skip).
    let first = unsafe { crate::loader::call_stub(base + PASS_ON, &PASS_ON_OLD, &pass_on) };
    // SAFETY: as above.
    let second = unsafe { crate::loader::call_stub(base + ASK, &ASK_OLD, &ask) };
    if first.is_ok() || second.is_ok() {
        crate::stubcounts::start();
    }
    match (first, second) {
        (Ok(()), Ok(())) => tracing::info!(
            "child guard: a child entity with no vtable is skipped instead of faulting (LARP_CHILD_GUARD=0 leaves the title's code)"
        ),
        (a, b) => tracing::warn!(pass_on = ?a, ask = ?b, "child guard: not fully installed (a site that did not match is left as it was)"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_skips_land_on_the_loop_test_and_the_next_child() {
        // The call over each site returns to its fifth byte, and the skip adds to that.
        assert_eq!(PASS_ON_STUB[15], 0x2c);
        assert_eq!(PASS_ON + 5 + PASS_ON_STUB[15] as usize, PASS_ON_SKIP_TO);
        assert_eq!(ASK_STUB[16], 0x3a);
        assert_eq!(ASK + 5 + ASK_STUB[16] as usize, ASK_SKIP_TO);
    }

    #[test]
    fn the_count_sits_at_the_skip_and_leaves_the_branches_alone() {
        for (stub, at, branch) in [(&PASS_ON_STUB[..], PASS_ON_SKIP_AT, 7), (&ASK_STUB[..], ASK_SKIP_AT, 5)] {
            let c = counted(stub, at, 0x1122_3344_5566_7788);
            assert_eq!(c.len(), stub.len() + 18);
            assert!(c.len() <= 48, "a detour slot is 48 bytes");
            assert_eq!(&c[..at], &stub[..at]);
            assert_eq!(&c[at..at + 4], &[0x41, 0x53, 0x49, 0xBB], "push r11; mov r11, imm64");
            assert_eq!(c[at + 4..at + 12], 0x1122_3344_5566_7788usize.to_le_bytes());
            assert_eq!(&c[at + 12..at + 18], &[0xF0, 0x49, 0xFF, 0x03, 0x41, 0x5B], "lock inc [r11]; pop r11");
            assert_eq!(&c[at + 18..], &stub[at..]);
            // The skip's own `add qword [rsp],n` follows, so the flags are the add's as before.
            assert_eq!(&c[at + 18..at + 22], &[0x48, 0x83, 0x04, 0x24]);
            // The branch lands on the start of the skip (the count), where it landed before.
            assert_eq!(branch + 1 + usize::from(c[branch]), at);
        }
    }

    #[test]
    fn a_child_with_a_vtable_gets_the_titles_own_instructions() {
        // The first stub starts with the title's `mov rax,[r15]` and jumps through the slot the title calls
        // (`ff 60 28` against `ff 50 28`); the second sets `edx` to the title's immediate.
        assert_eq!(&PASS_ON_STUB[..3], &PASS_ON_OLD[..3]);
        assert_eq!(&PASS_ON_STUB[8..11], &[0xff, 0x60, 0x28]);
        assert_eq!(&ASK_STUB[6..11], &ASK_OLD);
        assert_eq!(PASS_ON_STUB.last(), Some(&0xc3));
        assert_eq!(ASK_STUB.last(), Some(&0xc3));
        // The skip's jump over the call is exactly the call's three bytes (and the compare's `je` over `mov` + `ret`).
        assert_eq!(PASS_ON_STUB[7], 3);
        assert_eq!(ASK_STUB[5], 6);
    }
}
