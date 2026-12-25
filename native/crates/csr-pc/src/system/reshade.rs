//! csr: the player's own ReShade, loaded before the card's device only when asked (`LARP_RESHADE=1`, off by default).
//!
//! With the switch on, `ReShade64.dll` beside the game's program (the folder of `csr_native.dll`) is loaded by its whole path, with no other
//! folder searched for it or for what it loads but its own and Windows' (`LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32`),
//! before anything of ours asks Windows for a card: ReShade then wraps the device and the window's swap chain itself and runs its effects
//! where the picture is presented (after the upscaler, our panels and the game's HUD: its effects cover them too). Its path, size and BLAKE3
//! go into the log. csr never ships or fetches ReShade: the player puts it there (from reshade.me).
//!
//! While it runs, frame generation stays off (the generated pictures would pass ReShade by, or get its effects twice): the menu says why.
//! The gates' counts stay ours. The picture is ReShade's affair: opt-in by its nature. Off, nothing of this runs and nothing is looked for.
//!
//! Lineage: the idea and the load flags are Nerr's larp-nerr 7.0 (`hustler-pc/src/reshade.rs`, `LARP_RESHADE`), GPL-3.0-or-later; written
//! anew here. ReShade itself is crosire's (BSD-3-Clause), not part of csr.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

/// The file csr looks for, beside the game's program.
pub(crate) const FILE: &str = "ReShade64.dll";

/// It is loaded in this run.
static LOADED: AtomicBool = AtomicBool::new(false);

/// Whether `LARP_RESHADE` (its value) asks for it: an on word only.
fn asked_by(value: Option<&str>) -> bool {
    value.is_some_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "on" | "true" | "yes"))
}

/// Where it is looked for: beside the game's program.
fn path_in(program: &Path) -> PathBuf {
    program.join(FILE)
}

/// Whether ReShade runs in this run.
pub(crate) fn loaded() -> bool {
    LOADED.load(Relaxed)
}

/// Loads it if `LARP_RESHADE=1` asks for it, from `program` (the folder of the game's program). Before anything asks Windows for a card.
pub(crate) fn load(program: &Path) {
    if !asked_by(std::env::var("LARP_RESHADE").ok().as_deref()) {
        return;
    }
    let path = path_in(program);
    let bytes = match std::fs::read(&path) {
        Ok(bytes) => bytes,
        Err(e) => return tracing::warn!("ReShade: not loaded: {} cannot be read ({e}); put your own ReShade64.dll there (LARP_RESHADE)", path.display()),
    };
    let hash = blake3::hash(&bytes);
    let wide: Vec<u16> = {
        use std::os::windows::ffi::OsStrExt;
        path.as_os_str().encode_wide().chain(std::iter::once(0)).collect()
    };
    use windows_sys::Win32::System::LibraryLoader::{LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW};
    // SAFETY: a whole path ending in a nul; the player's own file, which they asked for by the switch.
    let module = unsafe { LoadLibraryExW(wide.as_ptr(), std::ptr::null_mut(), LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32) };
    if module.is_null() {
        let e = std::io::Error::last_os_error();
        return tracing::warn!("ReShade: {} ({} bytes, BLAKE3 {hash}) not loaded: {e}", path.display(), bytes.len());
    }
    LOADED.store(true, Relaxed);
    tracing::warn!(
        "ReShade: {} loaded ({} bytes, BLAKE3 {hash}; LARP_RESHADE=1): its effects change the picture, and frame generation stays off while it runs",
        path.display(),
        bytes.len()
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_an_on_word_loads_it() {
        assert!(!asked_by(None));
        for off in ["", "0", "off", "external", "2"] {
            assert!(!asked_by(Some(off)), "{off}");
        }
        assert!(asked_by(Some(" 1 ")) && asked_by(Some("ON")));
    }

    #[test]
    fn it_is_looked_for_beside_the_program_only() {
        assert_eq!(path_in(Path::new(r"C:\csr\bin")), Path::new(r"C:\csr\bin\ReShade64.dll"));
    }
}
