//! Fixes that only an administrator may make, made by csr.exe itself in a
//! second, elevated run that does that one thing and exits.
//!
//! The window never runs elevated. When the player presses such a fix and
//! answers its question, csr asks Windows to start `csr.exe --csr-fix
//! <what>` as administrator (Windows' own consent prompt: nothing happens
//! if it is answered no). That run makes exactly the one change named,
//! from a fixed list (nothing else can be asked of it), and its exit code
//! says how it went. It opens no window, starts nothing, and never starts
//! the game.

/// The argument of the elevated run.
pub const ARG: &str = "--csr-fix";

/// Windows' page file setting.
pub const MEMORY_KEY: &str =
    "SYSTEM\\CurrentControlSet\\Control\\Session Manager\\Memory Management";
pub const PAGING_FILES: &str = "PagingFiles";
/// "Automatically manage paging file size for all drives".
pub const PAGING_AUTO: &str = "?:\\pagefile.sys";
/// Hardware-accelerated GPU scheduling (2 on, 1 off).
pub const GRAPHICS_KEY: &str = "SYSTEM\\CurrentControlSet\\Control\\GraphicsDrivers";
pub const HAGS: &str = "HwSchMode";

/// What an elevated run may do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Admin {
    /// Let Windows manage the page file (all drives).
    PageFileAuto,
    /// Turn hardware-accelerated GPU scheduling on.
    HagsOn,
    /// NVIDIA's shader heap for this program (`system::nvprofile`): at
    /// least 1 GiB in its driver profile.
    NvHeap(std::path::PathBuf),
}

impl Admin {
    fn word(&self) -> &'static str {
        match self {
            Admin::PageFileAuto => "pagefile-auto",
            Admin::HagsOn => "hags-on",
            Admin::NvHeap(_) => "nv-heap",
        }
    }

    /// The command line of the elevated run.
    pub fn arguments(&self) -> String {
        match self {
            Admin::NvHeap(p) => format!("{ARG} {} \"{}\"", self.word(), p.display()),
            _ => format!("{ARG} {}", self.word()),
        }
    }
}

/// How an elevated run ended (its exit code).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ended {
    /// 0: changed; it holds after Windows restarts.
    Done,
    /// 2: it was already so; nothing changed.
    AlreadySo,
    /// 3: the run was not elevated after all.
    NotAdmin,
    /// Windows refused the change: its error (exit code 1000 + it).
    Failed(u32),
}

impl Ended {
    pub fn code(self) -> i32 {
        match self {
            Ended::Done => 0,
            Ended::AlreadySo => 2,
            Ended::NotAdmin => 3,
            Ended::Failed(e) => 1000 + e.min(100_000) as i32,
        }
    }

    pub fn of(code: u32) -> Self {
        match code {
            0 => Ended::Done,
            2 => Ended::AlreadySo,
            3 => Ended::NotAdmin,
            c if c >= 1000 => Ended::Failed(c - 1000),
            c => Ended::Failed(c),
        }
    }
}

/// The fix asked for by csr.exe's arguments, if this is an elevated run:
/// `Some(Err(()))` for one that is not on the list (refused).
pub fn parse(args: &[String]) -> Option<Result<Admin, ()>> {
    let at = args.iter().position(|a| a == ARG)?;
    Some(match args.get(at + 1).map(String::as_str) {
        Some("pagefile-auto") => Ok(Admin::PageFileAuto),
        Some("hags-on") => Ok(Admin::HagsOn),
        // The program by its full path: a file of that name that is there.
        Some("nv-heap") => match args.get(at + 2).map(std::path::PathBuf::from) {
            Some(p)
                if p.is_absolute()
                    && p.is_file()
                    && p.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe")) =>
            {
                Ok(Admin::NvHeap(p))
            }
            _ => Err(()),
        },
        _ => Err(()),
    })
}

/// The page file is managed by Windows for all drives.
pub fn paging_auto(files: &[String]) -> bool {
    files.len() == 1 && files[0].trim().eq_ignore_ascii_case(PAGING_AUTO)
}

/// The page file setting now (`None`: it could not be read).
pub fn paging_files() -> Option<Vec<String>> {
    #[cfg(windows)]
    {
        use super::registry::{HKEY_LOCAL_MACHINE, Value, read};
        match read(HKEY_LOCAL_MACHINE, MEMORY_KEY, PAGING_FILES) {
            Ok(Some(Value::Texts(t))) => Some(t),
            Ok(Some(Value::Text(t))) => Some(vec![t]),
            Ok(None) => Some(Vec::new()),
            _ => None,
        }
    }
    #[cfg(not(windows))]
    None
}

/// The text kept in `backups` before the page file is changed: what it was,
/// and where Windows has the setting to put it back by hand.
pub fn paging_backup_text(files: &[String], when: &str) -> String {
    let mut s =
        format!("Windows' page file setting (PagingFiles) before csr changed it, {when}:\n");
    if files.is_empty() {
        s.push_str("(none: no page file)\n");
    }
    for f in files {
        s.push_str(f);
        s.push('\n');
    }
    s.push_str(
        "\nTo set it again: System Properties > Advanced > Performance Settings > Advanced > \
         Virtual memory > Change.\n",
    );
    s
}

/// Runs the elevated fix (in the elevated run): its exit code.
pub fn run(fix: &Admin) -> Ended {
    if !super::is_elevated() {
        return Ended::NotAdmin;
    }
    #[cfg(windows)]
    {
        use super::registry::{HKEY_LOCAL_MACHINE, Value, read, write};
        let (key, name, value) = match fix {
            Admin::PageFileAuto => {
                if paging_files().is_some_and(|f| paging_auto(&f)) {
                    return Ended::AlreadySo;
                }
                (
                    MEMORY_KEY,
                    PAGING_FILES,
                    Value::Texts(vec![PAGING_AUTO.to_string()]),
                )
            }
            Admin::HagsOn => {
                if read(HKEY_LOCAL_MACHINE, GRAPHICS_KEY, HAGS) == Ok(Some(Value::Number(2))) {
                    return Ended::AlreadySo;
                }
                (GRAPHICS_KEY, HAGS, Value::Number(2))
            }
            Admin::NvHeap(program) => {
                return match super::nvprofile::write(program) {
                    Ok((before, now)) if before == Some(now) => Ended::AlreadySo,
                    Ok(_) => Ended::Done,
                    Err(_) => Ended::Failed(1),
                };
            }
        };
        match write(HKEY_LOCAL_MACHINE, key, name, &value) {
            Ok(()) => Ended::Done,
            Err(e) => Ended::Failed(e),
        }
    }
    #[cfg(not(windows))]
    {
        let _ = fix;
        Ended::Failed(1)
    }
}

/// Why the elevated run did not happen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AskError {
    /// Windows' consent prompt was answered no.
    Declined,
    Other(String),
}

/// Asks Windows to run the fix as administrator (its consent prompt), and
/// waits for that run to end. Call it off the window's thread.
pub fn ask(fix: &Admin) -> Result<Ended, AskError> {
    #[cfg(windows)]
    {
        use windows::Win32::Foundation::{CloseHandle, ERROR_CANCELLED};
        use windows::Win32::System::Threading::{
            GetExitCodeProcess, INFINITE, WaitForSingleObject,
        };
        use windows::Win32::UI::Shell::{
            SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW,
        };
        use windows::Win32::UI::WindowsAndMessaging::SW_HIDE;
        use windows::core::{HSTRING, PCWSTR, w};
        let exe = std::env::current_exe().map_err(|e| AskError::Other(e.to_string()))?;
        let file = HSTRING::from(exe.as_os_str());
        let args = HSTRING::from(fix.arguments());
        let mut info = SHELLEXECUTEINFOW {
            cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
            fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
            lpVerb: w!("runas"),
            lpFile: PCWSTR(file.as_ptr()),
            lpParameters: PCWSTR(args.as_ptr()),
            nShow: SW_HIDE.0,
            ..Default::default()
        };
        // SAFETY: the strings outlive the call; the process handle it gives is closed below.
        unsafe {
            if let Err(e) = ShellExecuteExW(&mut info) {
                return Err(if e.code() == ERROR_CANCELLED.to_hresult() {
                    AskError::Declined
                } else {
                    AskError::Other(e.message())
                });
            }
            if info.hProcess.is_invalid() {
                return Err(AskError::Other("no process".into()));
            }
            WaitForSingleObject(info.hProcess, INFINITE);
            let mut code = 1u32;
            let got = GetExitCodeProcess(info.hProcess, &mut code);
            let _ = CloseHandle(info.hProcess);
            got.map_err(|e| AskError::Other(e.message()))?;
            Ok(Ended::of(code))
        }
    }
    #[cfg(not(windows))]
    {
        let _ = fix;
        Err(AskError::Other("Windows only".into()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn a(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn only_listed_fixes_are_taken_and_read_back() {
        assert_eq!(parse(&a(&["--play"])), None);
        for fix in [Admin::PageFileAuto, Admin::HagsOn] {
            let args: Vec<String> = fix.arguments().split(' ').map(str::to_string).collect();
            assert_eq!(parse(&args), Some(Ok(fix)));
        }
        assert_eq!(parse(&a(&[ARG, "format-c"])), Some(Err(())));
        // The shader heap: only a program that is there, by its full path.
        let exe = std::env::current_exe().unwrap();
        let fix = Admin::NvHeap(exe.clone());
        assert!(
            fix.arguments()
                .ends_with(&format!("nv-heap \"{}\"", exe.display()))
        );
        assert_eq!(
            parse(&a(&[ARG, "nv-heap", &exe.display().to_string()])),
            Some(Ok(fix))
        );
        for bad in ["", "relative.exe", "C:\\no\\such\\csr.exe"] {
            assert_eq!(parse(&a(&[ARG, "nv-heap", bad])), Some(Err(())), "{bad}");
        }
        assert_eq!(parse(&a(&[ARG])), Some(Err(())));
        for e in [
            Ended::Done,
            Ended::AlreadySo,
            Ended::NotAdmin,
            Ended::Failed(5),
        ] {
            assert_eq!(Ended::of(e.code() as u32), e);
        }
        assert_eq!(Ended::of(1), Ended::Failed(1));
    }

    #[test]
    fn the_page_file_managed_by_windows_is_told_apart() {
        assert!(paging_auto(&a(&["?:\\pagefile.sys"])));
        assert!(!paging_auto(&a(&["C:\\pagefile.sys 1024 2048"])));
        assert!(!paging_auto(&[]));
        let t = paging_backup_text(&a(&["C:\\pagefile.sys 1024 2048"]), "2026-12-25 10:00");
        assert!(t.contains("C:\\pagefile.sys 1024 2048\n") && t.contains("Virtual memory"));
        assert!(paging_backup_text(&[], "x").contains("no page file"));
    }
}
