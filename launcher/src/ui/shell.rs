//! Opening folders, files and links with Windows, and a message box for
//! errors before the window exists.

use std::path::Path;

/// Opens a folder, file or `https://` link with its default program.
pub fn open(target: &str) {
    #[cfg(windows)]
    {
        use windows::Win32::UI::Shell::ShellExecuteW;
        use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
        use windows::core::{HSTRING, w};
        let target = HSTRING::from(target);
        // SAFETY: all strings outlive the call.
        unsafe {
            ShellExecuteW(None, w!("open"), &target, None, None, SW_SHOWNORMAL);
        }
    }
    #[cfg(not(windows))]
    let _ = target;
}

pub fn open_path(path: &Path) {
    open(&path.display().to_string());
}

/// Shows a file selected in Explorer. Explorer is started by its full
/// path in the Windows folder, never by a bare name that a file beside
/// csr.exe could answer.
pub fn reveal(path: &Path) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let windir = std::env::var_os("SystemRoot")
            .or_else(|| std::env::var_os("WINDIR"))
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| std::path::PathBuf::from("C:\\Windows"));
        let _ = std::process::Command::new(windir.join("explorer.exe"))
            .raw_arg(format!("/select,\"{}\"", path.display()))
            .spawn();
    }
    #[cfg(not(windows))]
    let _ = path;
}

/// Holds a named lock for this launcher folder while the window is open,
/// so a second csr started from the same folder cannot start a second
/// game. `None` when another one already holds it.
pub fn single_instance(root: &Path) -> Option<InstanceLock> {
    #[cfg(windows)]
    {
        use sha2::{Digest, Sha256};
        use windows::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError};
        use windows::Win32::System::Threading::CreateMutexW;
        use windows::core::HSTRING;
        let id: String = Sha256::digest(root.display().to_string().to_lowercase().as_bytes())
            .iter()
            .take(8)
            .map(|b| format!("{b:02x}"))
            .collect();
        let name = HSTRING::from(format!("Local\\csr-launcher-{id}"));
        // SAFETY: the name outlives the call; the handle is kept in the lock.
        let handle = unsafe { CreateMutexW(None, true, &name) }.ok()?;
        // SAFETY: reads the calling thread's last error.
        if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
            return None;
        }
        Some(InstanceLock { _handle: handle })
    }
    #[cfg(not(windows))]
    {
        let _ = root;
        Some(InstanceLock {})
    }
}

/// Released when the window closes (the process ends).
pub struct InstanceLock {
    #[cfg(windows)]
    _handle: windows::Win32::Foundation::HANDLE,
}

/// Whether the top strip of a window at this place (in points) is on a
/// screen there is now, so it can be dragged: a screen that was unplugged
/// leaves none. Asked before the window exists, while Windows still gives
/// this process its coordinates in points.
pub fn on_a_screen(place: &crate::config::WindowPlace) -> bool {
    #[cfg(windows)]
    {
        use windows::Win32::Foundation::RECT;
        use windows::Win32::Graphics::Gdi::{MONITOR_DEFAULTTONULL, MonitorFromRect};
        let strip = RECT {
            left: place.x + 40,
            top: place.y,
            right: place.x + place.w as i32 - 40,
            bottom: place.y + 32,
        };
        // SAFETY: a plain query with a rectangle of ours.
        !unsafe { MonitorFromRect(&strip, MONITOR_DEFAULTTONULL) }.is_invalid()
    }
    #[cfg(not(windows))]
    {
        let _ = place;
        false
    }
}

pub fn message_box(title: &str, text: &str) {
    #[cfg(windows)]
    {
        use windows::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW};
        use windows::core::HSTRING;
        // SAFETY: both strings outlive the call.
        unsafe {
            MessageBoxW(
                None,
                &HSTRING::from(text),
                &HSTRING::from(title),
                MB_OK | MB_ICONERROR,
            );
        }
    }
    #[cfg(not(windows))]
    eprintln!("{title}: {text}");
}
