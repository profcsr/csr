//! The structures' addresses kept apart from the game's own (gate G2).
//!
//! The structures for rays are a field of the card's addresses ([`super::field::Field`]), and the engine's memory is the process's. Both are
//! numbers in one entry of the game's: where a structure of one of its files is, the entry has the address of the file's bytes, and once ours
//! is built for it the address of ours ([`super::hooks_rays`], `of_file`, and the copy that moves one). An address in the structures' field is
//! taken for one of ours: a file's bytes that the process put at a number inside it were never built, and the building is missing from every
//! ray (reflections, shadows, light that bounces). So the process's addresses of the same numbers are reserved for as long as the field is
//! there: nothing of the game's can be put at them. Where a field's numbers were in use already, another field is made, up to 16 times.
//!
//! After Fidelity hustler-4 (808squigg, `rt.rs` `structure_buffer`) via Nerr's `render/numbers.rs` (both GPL-3.0-or-later), written anew.
use windows::Win32::System::Memory::{MEM_RELEASE, MEM_RESERVE, PAGE_NOACCESS, VirtualAlloc, VirtualFree};
use windows_sys::Win32::System::SystemInformation::{GetSystemInfo, SYSTEM_INFO};

/// So many fields are made, at the most, until one's numbers are free.
pub(super) const TRIES: usize = 16;

/// The process's addresses of a field's numbers, reserved until it goes (none where no process address has those numbers).
#[derive(Debug)]
pub(super) struct Apart {
    at: usize,
}

impl Drop for Apart {
    fn drop(&mut self) {
        if self.at != 0 {
            // SAFETY: our own reservation, made whole by `keep`.
            let _ = unsafe { VirtualFree(self.at as *mut _, 0, MEM_RELEASE) };
        }
    }
}

/// The highest address a program of this process may have.
fn highest() -> u64 {
    // SAFETY: a plain question into our own structure, which is all numbers.
    let mut info: SYSTEM_INFO = unsafe { std::mem::zeroed() };
    // SAFETY: as above.
    unsafe { GetSystemInfo(&mut info) };
    info.lpMaximumApplicationAddress as u64
}

/// What of `[va, va + span)` the process could have: from, bytes; none: nothing.
fn below(va: u64, span: u64, highest: u64) -> Option<(u64, u64)> {
    (va <= highest && span > 0).then(|| (va, span.min(highest + 1 - va)))
}

/// Keeps the process from the numbers `[va, va + span)`; none: some of them are the process's already.
pub(super) fn keep(va: u64, span: u64) -> Option<Apart> {
    let Some((at, bytes)) = below(va, span, highest()) else { return Some(Apart { at: 0 }) };
    // SAFETY: a reservation of addresses only, at a place that is free or refused.
    let made = unsafe { VirtualAlloc(Some(at as *const _), bytes as usize, MEM_RESERVE, PAGE_NOACCESS) };
    (made as u64 == at).then(|| Apart { at: made as usize })
}

/// Makes things with addresses (`make`, with the number of the try) until one's `span` bytes from `va_of` it are kept apart, up to [`TRIES`];
/// the others go. Without one: the last, and how many were tried.
pub(super) fn apart<T>(span: u64, mut make: impl FnMut(usize) -> Result<T, String>, va_of: impl Fn(&T) -> u64) -> Result<(T, Result<Apart, usize>), String> {
    let mut tried = Vec::new();
    for n in 0..TRIES {
        let made = make(n)?;
        if let Some(apart) = keep(va_of(&made), span) {
            return Ok((made, Ok(apart)));
        }
        // (Kept until the end, so that the next is somewhere else.)
        tried.push(made);
    }
    let last = tried.pop().ok_or("nothing was made")?;
    Ok((last, Err(TRIES)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_the_process_could_have_is_reserved() {
        assert_eq!(below(0x1000_0000, 0x2000, 0x7fff_ffff_ffff), Some((0x1000_0000, 0x2000)));
        assert_eq!(below(0x7fff_ffff_0000, 0x2_0000, 0x7fff_ffff_ffff), Some((0x7fff_ffff_0000, 0x1_0000)));
        assert_eq!(below(0x8000_0000_0000, 0x2000, 0x7fff_ffff_ffff), None);
    }

    /// Numbers the process has are refused, free ones kept until the reservation goes.
    #[test]
    fn numbers_in_use_are_refused_and_free_ones_kept() {
        const SPAN: usize = 1 << 24;
        // SAFETY: plain reservations of our own.
        let free = unsafe { VirtualAlloc(None, SPAN, MEM_RESERVE, PAGE_NOACCESS) } as u64;
        assert_ne!(free, 0);
        // SAFETY: as above.
        unsafe { VirtualFree(free as *mut _, 0, MEM_RELEASE).unwrap() };
        let kept = keep(free, SPAN as u64).expect("free numbers");
        assert!(keep(free, SPAN as u64).is_none(), "kept already");
        drop(kept);
        assert!(keep(free, SPAN as u64).is_some(), "free again");
        assert!(keep(0x8000_0000_0000, 1 << 20).is_some(), "no process address has them");
    }

    #[test]
    fn another_is_made_until_one_is_apart() {
        const SPAN: usize = 1 << 24;
        // SAFETY: as above.
        let used = unsafe { VirtualAlloc(None, SPAN, MEM_RESERVE, PAGE_NOACCESS) } as u64;
        // SAFETY: as above.
        let free = unsafe { VirtualAlloc(None, SPAN, MEM_RESERVE, PAGE_NOACCESS) } as u64;
        // SAFETY: as above.
        unsafe { VirtualFree(free as *mut _, 0, MEM_RELEASE).unwrap() };
        let (made, kept) = apart(SPAN as u64, |n| Ok(if n < 3 { used } else { free }), |&va| va).unwrap();
        assert_eq!(made, free);
        assert!(kept.is_ok());
        let (made, none) = apart(SPAN as u64, |_| Ok(used), |&va| va).unwrap();
        assert_eq!((made, none.unwrap_err()), (used, TRIES));
        // SAFETY: as above.
        unsafe { VirtualFree(used as *mut _, 0, MEM_RELEASE).unwrap() };
    }
}
