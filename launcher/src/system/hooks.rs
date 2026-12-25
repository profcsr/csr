//! Programs that hook into a game's frames (overlays) or stand between a
//! pad and the game (remappers), by the process names they run under. csr
//! only says which ones run; it never closes or changes them.

/// What such a program does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Draws into the game's frames (it hooks Direct3D 12's present).
    Overlay,
    /// Reads a pad and feeds the game another one, or keys.
    Remapper,
}

/// A known program: its process name (lower case) and the name shown.
pub struct Known {
    pub process: &'static str,
    pub name: &'static str,
    pub kind: Kind,
}

const fn o(process: &'static str, name: &'static str) -> Known {
    Known {
        process,
        name,
        kind: Kind::Overlay,
    }
}

const fn r(process: &'static str, name: &'static str) -> Known {
    Known {
        process,
        name,
        kind: Kind::Remapper,
    }
}

pub const KNOWN: &[Known] = &[
    o("rtss.exe", "RivaTuner Statistics Server"),
    o("msiafterburner.exe", "MSI Afterburner"),
    o("discord.exe", "Discord"),
    o("gameoverlayui.exe", "Steam overlay"),
    o("nvidia overlay.exe", "NVIDIA overlay"),
    o("nvidia share.exe", "NVIDIA overlay"),
    o("radeonsoftware.exe", "AMD Software: Adrenalin"),
    o("gamebar.exe", "Xbox Game Bar"),
    o("obs64.exe", "OBS Studio"),
    o("overwolf.exe", "Overwolf"),
    r("ds4windows.exe", "DS4Windows"),
    r("steam.exe", "Steam Input"),
    r("rewasd.exe", "reWASD"),
    r("rewasdengine.exe", "reWASD"),
    r("rewasdservice.exe", "reWASD"),
    r("x360ce.exe", "x360ce"),
    r("joytokey.exe", "JoyToKey"),
    r("dsx.exe", "DSX"),
    r("inputmapper.exe", "InputMapper"),
    r("betterjoy.exe", "BetterJoy"),
    r("betterjoyforcemu.exe", "BetterJoy"),
    r("antimicrox.exe", "AntiMicroX"),
];

/// The names of the known programs of `kind` among running process names
/// (any case), each once, in the list's order.
pub fn found(running: &[String], kind: Kind) -> Vec<&'static str> {
    let mut out: Vec<&'static str> = Vec::new();
    for k in KNOWN.iter().filter(|k| k.kind == kind) {
        if running.iter().any(|p| p.eq_ignore_ascii_case(k.process)) && !out.contains(&k.name) {
            out.push(k.name);
        }
    }
    out
}

/// The file names of the processes running now (empty when they cannot be
/// listed).
pub fn running() -> Vec<String> {
    #[cfg(windows)]
    {
        use windows::Win32::Foundation::CloseHandle;
        use windows::Win32::System::Diagnostics::ToolHelp::{
            CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
            TH32CS_SNAPPROCESS,
        };
        let mut out = Vec::new();
        // SAFETY: a snapshot this owns and closes; the entry says its size.
        unsafe {
            let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
                return out;
            };
            let mut e = PROCESSENTRY32W {
                dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
                ..Default::default()
            };
            let mut more = Process32FirstW(snap, &mut e).is_ok();
            while more {
                let len = e.szExeFile.iter().position(|&c| c == 0).unwrap_or(0);
                out.push(String::from_utf16_lossy(&e.szExeFile[..len]));
                more = Process32NextW(snap, &mut e).is_ok();
            }
            let _ = CloseHandle(snap);
        }
        out
    }
    #[cfg(not(windows))]
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_programs_are_found_by_name_once_each() {
        let running: Vec<String> = [
            "explorer.exe",
            "RTSS.exe",
            "reWASDEngine.exe",
            "reWASD.exe",
            "steam.exe",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        assert_eq!(
            found(&running, Kind::Overlay),
            ["RivaTuner Statistics Server"]
        );
        assert_eq!(found(&running, Kind::Remapper), ["Steam Input", "reWASD"]);
        assert!(found(&[], Kind::Overlay).is_empty());
        assert!(
            KNOWN
                .iter()
                .all(|k| k.process == k.process.to_ascii_lowercase())
        );
    }
}
