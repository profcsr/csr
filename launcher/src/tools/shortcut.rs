//! A desktop shortcut that plays without the window: `csr.exe --play
//! <profile>` (see `ui::quick`).

use std::path::{Path, PathBuf};

/// The shortcut's file name: `csr Play.lnk`, or with the player profile's
/// name for another profile. Characters a file name cannot hold are left out.
pub fn file_name(player: &str, name: &str) -> String {
    if player == crate::config::PLAYER_MAIN {
        return "csr Play.lnk".to_string();
    }
    let clean: String = name
        .chars()
        .filter(|c| !c.is_control() && !r#"<>:"/\|?*"#.contains(*c))
        .collect();
    let clean = clean.trim().trim_end_matches('.');
    if clean.is_empty() {
        format!("csr Play ({player}).lnk")
    } else {
        format!("csr Play ({clean}).lnk")
    }
}

/// The command line the shortcut gives csr.exe.
pub fn arguments(player: &str) -> String {
    format!("--play {player}")
}

/// The signed-in user's desktop folder.
pub fn desktop() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        use windows::Win32::System::Com::CoTaskMemFree;
        use windows::Win32::UI::Shell::{
            FOLDERID_Desktop, KNOWN_FOLDER_FLAG, SHGetKnownFolderPath,
        };
        // SAFETY: Windows gives the path in memory of its own, freed here once read.
        unsafe {
            let p = SHGetKnownFolderPath(&FOLDERID_Desktop, KNOWN_FOLDER_FLAG(0), None).ok()?;
            let path = p.to_string().ok();
            CoTaskMemFree(Some(p.0 as *const _));
            path.map(PathBuf::from)
        }
    }
    #[cfg(not(windows))]
    None
}

/// Makes (or replaces) the shortcut `link` to `target` with `args`, started
/// in `dir`, with `target`'s icon. Runs COM on the calling thread: call it
/// off the window's thread.
pub fn create(link: &Path, target: &Path, args: &str, dir: &Path) -> std::io::Result<()> {
    #[cfg(windows)]
    {
        use windows::Win32::System::Com::{
            CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
            CoUninitialize, IPersistFile,
        };
        use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};
        use windows::core::{HSTRING, Interface};
        let io = |e: windows::core::Error| std::io::Error::other(e.message());
        // SAFETY: COM is started for this thread and ended below; every string outlives its call.
        unsafe {
            let started = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
            let made = (|| -> windows::core::Result<()> {
                let shell: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
                shell.SetPath(&HSTRING::from(target.as_os_str()))?;
                shell.SetArguments(&HSTRING::from(args))?;
                shell.SetWorkingDirectory(&HSTRING::from(dir.as_os_str()))?;
                shell.SetIconLocation(&HSTRING::from(target.as_os_str()), 0)?;
                shell.SetDescription(&HSTRING::from("csr: play"))?;
                let file: IPersistFile = shell.cast()?;
                file.Save(&HSTRING::from(link.as_os_str()), true)
            })();
            if started {
                CoUninitialize();
            }
            made.map_err(io)
        }
    }
    #[cfg(not(windows))]
    {
        let _ = (link, target, args, dir);
        Err(std::io::Error::other("shortcuts are made on Windows only"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shortcut_is_named_for_its_profile_and_plays_it() {
        assert_eq!(file_name("main", "Main"), "csr Play.lnk");
        assert_eq!(file_name("p2", "Ana"), "csr Play (Ana).lnk");
        assert_eq!(file_name("p3", "a/b:c?"), "csr Play (abc).lnk");
        assert_eq!(file_name("p4", " ?* "), "csr Play (p4).lnk");
        assert_eq!(arguments("p2"), "--play p2");
    }
}
