//! What the patches ask of the loader: upstream's own (`csr_loader`), and the placements upstream lacks ([`call_stub_then`],
//! [`jump_stub`], [`jmp_site`]) and the title's TLS block ([`title_tls_block`]), from larp's loader (`crates/larp-loader/src/detour.rs`,
//! `tls.rs`; `jump_stub` from Clancy v2.0.1, GPL-3.0), on pages of our own.
pub use csr_loader::{DetourError, call_site, call_stub, detour, patch, replace, title_tls_index};

use std::sync::Mutex;

use windows_sys::Win32::System::Diagnostics::Debug::FlushInstructionCache;
use windows_sys::Win32::System::Memory::{PAGE_EXECUTE_READ, PAGE_EXECUTE_READWRITE, VirtualProtect};
use windows_sys::Win32::System::Threading::GetCurrentProcess;

const PAGE: usize = 0x1000;
/// A stub's room: as larp's loader allows.
const SLOT: usize = 64;
/// How far a page may lie from the code that calls into it.
const REACH: usize = 0x6000_0000;
/// The most bytes a stub's call or jump may stand over.
const MAX_DISPLACED: usize = 19;

/// Our pages near title code: where each is, and the bytes of it used.
static PAGES: Mutex<Vec<(usize, usize)>> = Mutex::new(Vec::new());

/// `need` bytes of a page of ours within reach of `target`, written with `code(at)` and made executable: where they are.
fn place(target: usize, need: usize, code: impl Fn(usize) -> Vec<u8>) -> Result<usize, DetourError> {
    let mut pages = PAGES.lock().unwrap_or_else(|e| e.into_inner());
    let serves = |&(page, used): &(usize, usize)| page.abs_diff(target) <= REACH && used + need <= PAGE;
    let index = match pages.iter().position(serves) {
        Some(index) => index,
        None => {
            pages.push((csr_loader::near_data(target, PAGE)?, 0));
            pages.len() - 1
        }
    };
    let (page, used) = pages[index];
    let at = page + used;
    let bytes = code(at);
    if bytes.len() > need {
        return Err(DetourError::Length(bytes.len()));
    }
    // SAFETY: our page; code in it runs only once it is executable again.
    unsafe {
        let mut was = 0u32;
        if VirtualProtect(page as *const _, PAGE, PAGE_EXECUTE_READWRITE, &mut was) == 0 {
            return Err(DetourError::Protect(page));
        }
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), at as *mut u8, bytes.len());
        VirtualProtect(page as *const _, PAGE, PAGE_EXECUTE_READ, &mut was);
        FlushInstructionCache(GetCurrentProcess(), at as *const _, bytes.len());
    }
    pages[index].1 = used + need;
    Ok(at)
}

/// [`call_stub`] (a call to `stub` over the instructions `old` at `target`), with the bytes `tail` (position-dependent code of the caller's,
/// such as a compare and a branch the title's code had) written right after the call, at `target + 5`; what is left of `old` becomes no-ops.
///
/// # Safety
/// As [`csr_loader::call_stub`]; `tail` is code that may run after the stub returns, at that address, and ends within `old`.
pub unsafe fn call_stub_then(target: usize, old: &[u8], stub: &[u8], tail: &[u8]) -> Result<(), DetourError> {
    if !(5..=MAX_DISPLACED).contains(&old.len()) {
        return Err(DetourError::Length(old.len()));
    }
    if stub.len() > SLOT {
        return Err(DetourError::Length(stub.len()));
    }
    if 5 + tail.len() > old.len() {
        return Err(DetourError::Length(tail.len()));
    }
    // SAFETY: mapped code, by contract.
    if unsafe { std::slice::from_raw_parts(target as *const u8, old.len()) } != old {
        return Err(DetourError::OtherCode(target));
    }
    let at = place(target, SLOT, |_| stub.to_vec())?;
    let to = i32::try_from(at as i64 - (target + 5) as i64).map_err(|_| DetourError::Reach(at))?;
    let mut new = vec![0x90u8; old.len()];
    new[0] = 0xE8;
    new[1..5].copy_from_slice(&to.to_le_bytes());
    new[5..5 + tail.len()].copy_from_slice(tail);
    // SAFETY: as this function's contract.
    unsafe { patch(target, old, &new) }
}

/// Puts the code `build` makes for its own address in a page of ours near `target` and writes a jump to it over the instructions `old` there
/// (five bytes or more; traps over what is left of them). The code leaves by jumps of its own, which `build` aims from the address it is
/// given; `build` is called twice, first to learn the length. Returns where the code was put. On an error the code is as it was.
///
/// # Safety
/// `target` is mapped code whose bytes `old` are whole instructions that no branch from outside enters but at their first; the code may run
/// in their place and keeps every register and flag the title's code after its exits reads; no thread is executing those bytes.
pub unsafe fn jump_stub(target: usize, old: &[u8], build: impl Fn(usize) -> Vec<u8>) -> Result<usize, DetourError> {
    if old.len() < 5 {
        return Err(DetourError::Length(old.len()));
    }
    let need = build(target).len().next_multiple_of(16);
    if need == 0 || need > PAGE {
        return Err(DetourError::Length(need));
    }
    // SAFETY: mapped code, by contract.
    if unsafe { std::slice::from_raw_parts(target as *const u8, old.len()) } != old {
        return Err(DetourError::OtherCode(target));
    }
    let at = place(target, need, &build)?;
    let to = i32::try_from(at as i64 - (target + 5) as i64).map_err(|_| DetourError::Reach(at))?;
    let mut new = vec![0xCCu8; old.len()];
    new[0] = 0xE9;
    new[1..5].copy_from_slice(&to.to_le_bytes());
    // SAFETY: as this function's contract.
    unsafe { patch(target, old, &new) }?;
    Ok(at)
}

/// `jmp [rip+0]` and the address after it: a relay to code anywhere.
fn relay(hook: usize) -> Vec<u8> {
    let mut code = vec![0xFF, 0x25, 0, 0, 0, 0];
    code.extend_from_slice(&(hook as u64).to_le_bytes());
    code
}

/// As [`call_site`] for a tail jump: makes the jump at `target` (the five bytes `old`: `E9` and a 32-bit displacement) go to `hook` in
/// place of the function it named, through a relay in a page of ours; `hook` has that function's signature (it returns to the jump's
/// caller). On an error the code is as it was. As larp's `jmp_site`.
///
/// # Safety
/// `target` is a direct jump in mapped code whose bytes are `old`; `hook` may be jumped to there and lives as long as the process; no
/// thread is executing those bytes (they go in before the title runs).
pub unsafe fn jmp_site(target: usize, old: &[u8; 5], hook: usize) -> Result<(), DetourError> {
    if old[0] != 0xE9 {
        return Err(DetourError::OtherCode(target));
    }
    // SAFETY: mapped code, by contract.
    if unsafe { std::slice::from_raw_parts(target as *const u8, 5) } != old {
        return Err(DetourError::OtherCode(target));
    }
    let at = place(target, 16, |_| relay(hook))?;
    let to = i32::try_from(at as i64 - (target + 5) as i64).map_err(|_| DetourError::Reach(at))?;
    let mut new = [0xE9u8; 5];
    new[1..].copy_from_slice(&to.to_le_bytes());
    // SAFETY: as this function's contract.
    unsafe { patch(target, old, &new) }
}

/// The title's static TLS block of the calling thread (what its `gs:[0x58]` then `[index]` reads), if the image is mapped, has static TLS
/// and this thread has its block. As larp's `larp_loader::title_tls_block`.
pub fn title_tls_block() -> Option<usize> {
    let index = title_tls_index()?;
    let array: usize;
    // SAFETY: the thread's TLS array pointer (TEB+0x58), a plain load.
    unsafe { std::arch::asm!("mov {}, gs:[0x58]", out(reg) array, options(nostack, readonly, preserves_flags)) };
    if array == 0 {
        return None;
    }
    // SAFETY: the array has a slot for every TLS index of the process, and `index` is the one the OS gave the title's image.
    let block = unsafe { ((array + index as usize * 8) as *const usize).read() };
    (block != 0).then_some(block)
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_relay_jumps_through_the_address_after_it() {
        let code = super::relay(0x1122_3344_5566_7788);
        assert_eq!(code.len(), 14);
        assert_eq!(code[..6], [0xFF, 0x25, 0, 0, 0, 0]);
        assert_eq!(code[6..], 0x1122_3344_5566_7788u64.to_le_bytes());
    }

    #[test]
    fn a_jump_site_refuses_a_call() {
        let code = [0xE8u8, 0, 0, 0, 0];
        // SAFETY: refused on the opcode before anything is read or written.
        let r = unsafe { super::jmp_site(code.as_ptr() as usize, &code, 0) };
        assert!(r.is_err());
    }
}
