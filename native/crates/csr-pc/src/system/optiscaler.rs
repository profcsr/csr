//! OptiScaler, the player's own `dxgi.dll` proxy that takes over the FidelityFX calls and answers them with XeSS or its own frame generation,
//! as the row `optiscaler` (`LARP_OPTISCALER`) asks it, and as it is in this run.
//!
//! The program imports `dxgi.dll` before its first line runs, so the proxy is in or out of a run from its start: it is the `dxgi.dll` beside
//! the program, copied there from `optiscaler\dxgi.dll` (the player's own file, never downloaded). The row is taken at the next start: chosen
//! on, the copy is put there now; chosen off, a copy that is the same file as `optiscaler\dxgi.dll` is taken away (renamed first where this run
//! has it loaded, and the rest done at the next start). A `dxgi.dll` beside the program that is not that file is never touched, and with the
//! row not chosen nothing is touched at all. In a run OptiScaler is in, csr's own XeSS and XeSS frame generation stay off, so Intel's runtimes
//! are never loaded twice.
//!
//! From our earlier larp (picks155x `crates/larp-gpu/src/optiscaler.rs`, where the launcher moved the file), GPL-3.0-or-later. A third-party
//! file of the player's: opt-in; on Radeon cards crashes and flicker were reported with it.
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

const PROXY: &str = "dxgi.dll";
const FOLDER: &str = "optiscaler";
/// A copy taken away while this run had it loaded, removed at the next start.
const OFF: &str = "dxgi.dll.csr-off";

fn program_folder() -> Option<PathBuf> {
    std::env::current_exe().ok()?.parent().map(Path::to_path_buf)
}

/// The full path of the `dxgi.dll` this process loaded.
fn loaded() -> Option<PathBuf> {
    use windows_sys::Win32::System::LibraryLoader::{GetModuleFileNameW, GetModuleHandleW};
    let name: Vec<u16> = PROXY.encode_utf16().chain([0]).collect();
    // SAFETY: a name with an end; no reference is taken.
    let module = unsafe { GetModuleHandleW(name.as_ptr()) };
    if module.is_null() {
        return None;
    }
    let mut path = [0u16; 1024];
    // SAFETY: a loaded module and room for its path.
    let len = unsafe { GetModuleFileNameW(module, path.as_mut_ptr(), path.len() as u32) } as usize;
    (len > 0 && len < path.len()).then(|| PathBuf::from(String::from_utf16_lossy(&path[..len])))
}

/// OptiScaler runs in this process: the `dxgi.dll` loaded is the one beside the program (Windows' own is in the system folder).
pub(crate) fn active() -> bool {
    static ACTIVE: OnceLock<bool> = OnceLock::new();
    *ACTIVE.get_or_init(|| {
        let (Some(dxgi), Some(folder)) = (loaded(), program_folder()) else { return false };
        dxgi.parent().is_some_and(|p| p.as_os_str().eq_ignore_ascii_case(folder.as_os_str()))
    })
}

/// What to do with the files beside the program for the row's choice.
#[derive(Debug, PartialEq, Eq)]
enum Step {
    Nothing,
    /// The player's file to its place.
    Put,
    /// Our copy away.
    TakeAway,
    /// Another `dxgi.dll` is there: left as it is.
    NotOurs,
    /// Chosen on, and there is no `optiscaler\dxgi.dll`.
    NoSource,
}

/// `wanted`: the row (none: not chosen); `source`, `placed`: the bytes of `optiscaler\dxgi.dll` and of `dxgi.dll` beside the program, where there are.
fn step(wanted: Option<bool>, source: Option<&[u8]>, placed: Option<&[u8]>) -> Step {
    match (wanted, source, placed) {
        (None, ..) => Step::Nothing,
        (Some(true), None, _) => Step::NoSource,
        (Some(true), Some(_), None) => Step::Put,
        (Some(true), Some(s), Some(p)) if s == p => Step::Nothing,
        (Some(false), Some(s), Some(p)) if s == p => Step::TakeAway,
        (_, _, Some(_)) => Step::NotOurs,
        (Some(false), _, None) => Step::Nothing,
    }
}

/// The row's choice: the files arranged for the next start, and what this run has said in the log.
pub(crate) fn ask(wanted: Option<bool>) {
    static SAID: std::sync::Once = std::sync::Once::new();
    let Some(folder) = program_folder() else { return };
    SAID.call_once(|| {
        let _ = std::fs::remove_file(folder.join(OFF));
        if active() || wanted.is_some() {
            tracing::info!("OptiScaler: {} (row: {wanted:?})", if active() { "runs (dxgi.dll beside the program); csr's own XeSS stays off" } else { "not in this run" });
        }
    });
    let (source, placed) = (folder.join(FOLDER).join(PROXY), folder.join(PROXY));
    let (s, p) = (std::fs::read(&source).ok(), std::fs::read(&placed).ok());
    match step(wanted, s.as_deref(), p.as_deref()) {
        Step::Nothing => {}
        Step::Put => match std::fs::copy(&source, &placed) {
            Ok(_) => tracing::info!("OptiScaler: {} is beside the program for the next start", PROXY),
            Err(e) => tracing::warn!("OptiScaler: {} not copied beside the program: {e}", source.display()),
        },
        Step::TakeAway => {
            // (A file this run has loaded cannot be deleted, but it can be renamed.)
            let gone = std::fs::remove_file(&placed).or_else(|_| std::fs::rename(&placed, folder.join(OFF)));
            match gone {
                Ok(()) => tracing::info!("OptiScaler: the copy beside the program is taken away for the next start"),
                Err(e) => tracing::warn!("OptiScaler: the copy beside the program stays: {e}"),
            }
        }
        Step::NotOurs => tracing::warn!("OptiScaler: the {PROXY} beside the program is not optiscaler\\{PROXY}: left as it is"),
        Step::NoSource => tracing::warn!("OptiScaler: chosen, but there is no {}", source.display()),
    }
}

/// Why csr's own XeSS stays off in this run, if it does.
pub(crate) fn keeps_xess_off() -> Option<&'static str> {
    active().then_some("OptiScaler runs in this process (dxgi.dll beside the program): csr's own XeSS stays off")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_player_s_own_file_is_moved_and_only_when_chosen() {
        let (ours, other) = (&b"optiscaler"[..], &b"another proxy"[..]);
        assert_eq!(step(None, Some(ours), Some(ours)), Step::Nothing, "not chosen: nothing touched");
        assert_eq!(step(None, Some(ours), None), Step::Nothing);
        assert_eq!(step(Some(true), Some(ours), None), Step::Put);
        assert_eq!(step(Some(true), Some(ours), Some(ours)), Step::Nothing);
        assert_eq!(step(Some(true), Some(ours), Some(other)), Step::NotOurs);
        assert_eq!(step(Some(true), None, None), Step::NoSource);
        assert_eq!(step(Some(false), Some(ours), Some(ours)), Step::TakeAway);
        assert_eq!(step(Some(false), Some(ours), Some(other)), Step::NotOurs);
        assert_eq!(step(Some(false), None, Some(other)), Step::NotOurs);
        assert_eq!(step(Some(false), Some(ours), None), Step::Nothing);
    }
}
