//! Starts the engine and watches it until it exits.

use std::fs::{self, File};
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use super::env::{LaunchPlan, Mode};
use super::logparse::Progress;

/// News from the watcher thread.
#[derive(Debug)]
pub enum Event {
    Progress(Progress),
    /// The engine exited; `None` when it was stopped without an exit code.
    Exited(Option<i32>),
    /// Waiting on the engine failed.
    Lost(String),
}

/// A running engine.
pub struct Session {
    pub mode: Mode,
    pub started: Instant,
    /// The program started.
    pub program: PathBuf,
    pub log: PathBuf,
    /// The program's console output (a file of its own beside the log).
    pub console: PathBuf,
    pub progress: Progress,
    child: Arc<Mutex<Child>>,
    events: Receiver<Event>,
}

impl Session {
    /// Starts the engine as planned. The previous log is kept as
    /// `<name>.prev.log`; inherited `HUSTLER_*`, `LARP_*` and `CSR_*`
    /// variables are cleared so only the launcher's settings apply.
    pub fn start(plan: &LaunchPlan, mode: Mode) -> io::Result<Self> {
        if let Some(dir) = plan.log.parent() {
            fs::create_dir_all(dir)?;
        }
        keep_previous(&plan.log, "prev.log");
        // The frame-time file of the last session is kept beside it too.
        if let Some((_, ft)) = plan.env.iter().find(|(k, _)| k == "LARP_FRAME_TIMES") {
            keep_previous(Path::new(ft), "prev.txt");
        }
        if let Some(source) = &plan.source {
            let to = plan.install_to.as_ref().unwrap_or(&plan.program);
            super::env::install_engine(source, to)?;
        }
        // The program writes its log itself (`HUSTLER_LOG_FILE`): its console
        // output, which repeats the log, goes to a file of its own.
        keep_previous(&plan.console, "prev.txt");
        let out = File::create(&plan.console)?;
        let err = out.try_clone()?;

        let mut cmd = Command::new(&plan.program);
        cmd.current_dir(&plan.cwd)
            .stdin(Stdio::null())
            .stdout(out)
            .stderr(err);
        let cleared = &super::native::CLEARED_PREFIXES;
        let mut removed = Vec::new();
        for (key, _) in std::env::vars_os() {
            let name = key.to_string_lossy().to_ascii_uppercase();
            if cleared.iter().any(|p| name.starts_with(p)) {
                removed.push(key.to_string_lossy().into_owned());
                cmd.env_remove(key);
            }
        }
        for (k, v) in &plan.env {
            cmd.env(k, v);
        }
        with_priority(&mut cmd, plan.priority);
        let child = Arc::new(Mutex::new(cmd.spawn()?));
        let pid = child.lock().ok().map(|c| c.id());
        crate::tools::launchlog::started(&plan.program, &plan.env, &removed, mode, pid);

        let (tx, rx) = mpsc::channel();
        let watched = Arc::clone(&child);
        let log = plan.log.clone();
        thread::Builder::new()
            .name("csr-watch".into())
            .spawn(move || watch(watched, log, mode, tx))?;

        Ok(Self {
            mode,
            started: Instant::now(),
            program: plan.program.clone(),
            log: plan.log.clone(),
            console: plan.console.clone(),
            progress: Progress::default(),
            child,
            events: rx,
        })
    }

    /// Events since the last call.
    pub fn poll(&mut self) -> Vec<Event> {
        let events: Vec<Event> = self.events.try_iter().collect();
        for e in &events {
            if let Event::Progress(p) = e {
                self.progress = *p;
            }
        }
        events
    }

    /// The engine's process id.
    pub fn pid(&self) -> Option<u32> {
        self.child.lock().ok().map(|c| c.id())
    }

    /// Asks the engine to close as a window would be closed (the title may
    /// ask first). Returns whether a window got the request.
    pub fn close(&self) -> bool {
        self.pid().is_some_and(close_windows)
    }

    /// Ends the engine at once (the user asked to stop it).
    pub fn kill(&self) {
        if let Ok(mut c) = self.child.lock() {
            let _ = c.kill();
        }
    }

    pub fn elapsed(&self) -> Duration {
        self.started.elapsed()
    }

    /// What the finished session's log says (with a panic only the native
    /// program's console output has).
    pub fn summary(&self) -> super::Summary {
        summary_of(&self.log, &self.console)
    }
}

/// A log's summary; `console`, when another file, adds what only it has
/// (a panic is written there, not to the log).
pub fn summary_of(log: &Path, console: &Path) -> super::Summary {
    let mut s = super::summarize(&read_log(log));
    if console != log {
        s.add_console(&read_log(console));
    }
    s
}

fn watch(child: Arc<Mutex<Child>>, log: PathBuf, mode: Mode, tx: Sender<Event>) {
    let mut progress = Progress::default();
    let mut offset = 0u64;
    let mut last_read = Instant::now();
    loop {
        let status = match child.lock() {
            Ok(mut c) => c.try_wait(),
            Err(_) => Err(io::Error::other("watcher lock poisoned")),
        };
        match status {
            Ok(Some(s)) => {
                if mode == Mode::PrepareShaders {
                    read_more(&log, &mut offset, &mut progress);
                    let _ = tx.send(Event::Progress(progress));
                }
                let _ = tx.send(Event::Exited(s.code()));
                return;
            }
            Ok(None) => {}
            Err(e) => {
                let _ = tx.send(Event::Lost(e.to_string()));
                return;
            }
        }
        if mode == Mode::PrepareShaders && last_read.elapsed() >= Duration::from_secs(1) {
            last_read = Instant::now();
            if read_more(&log, &mut offset, &mut progress)
                && tx.send(Event::Progress(progress)).is_err()
            {
                return;
            }
        }
        thread::sleep(Duration::from_millis(250));
    }
}

/// Reads log text written since `offset`; true when anything was read.
fn read_more(log: &Path, offset: &mut u64, progress: &mut Progress) -> bool {
    let Ok(mut f) = File::open(log) else {
        return false;
    };
    if f.seek(SeekFrom::Start(*offset)).is_err() {
        return false;
    }
    let mut buf = Vec::new();
    if f.read_to_end(&mut buf).is_err() || buf.is_empty() {
        return false;
    }
    // Only complete lines; the rest is read next time.
    let Some(end) = buf.iter().rposition(|&b| b == b'\n') else {
        return false;
    };
    *offset += end as u64 + 1;
    progress.feed(&String::from_utf8_lossy(&buf[..=end]));
    true
}

/// Moves `path` aside as `<stem>.<ext>` (e.g. `play.prev.log`), replacing
/// the one before.
fn keep_previous(path: &Path, ext: &str) {
    if path.is_file() {
        let prev = path.with_extension(ext);
        let _ = fs::remove_file(&prev);
        let _ = fs::rename(path, &prev);
    }
}

/// Posts WM_CLOSE to every visible top-level window of a process.
#[cfg(windows)]
pub fn close_windows(pid: u32) -> bool {
    use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetWindowThreadProcessId, IsWindowVisible, PostMessageW, WM_CLOSE,
    };
    use windows::core::BOOL;
    struct Find {
        pid: u32,
        posted: usize,
    }
    unsafe extern "system" fn each(hwnd: HWND, l: LPARAM) -> BOOL {
        // SAFETY: `l` is the address of the `Find` below, alive for the call.
        let find = unsafe { &mut *(l.0 as *mut Find) };
        let mut owner = 0u32;
        // SAFETY: plain window queries on a handle Windows gave us.
        unsafe {
            GetWindowThreadProcessId(hwnd, Some(&mut owner));
            if owner == find.pid
                && IsWindowVisible(hwnd).as_bool()
                && PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0)).is_ok()
            {
                find.posted += 1;
            }
        }
        BOOL(1)
    }
    let mut find = Find { pid, posted: 0 };
    // SAFETY: the callback only reads and writes `find` through the pointer.
    let _ = unsafe { EnumWindows(Some(each), LPARAM(&mut find as *mut Find as isize)) };
    find.posted > 0
}

#[cfg(not(windows))]
pub fn close_windows(_pid: u32) -> bool {
    false
}

/// A child process's priority class.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Priority {
    #[default]
    Normal,
    /// Work that may run while the player plays (making the pack).
    BelowNormal,
    /// The player asked for every core: he does not play meanwhile.
    High,
}

#[cfg(windows)]
pub(crate) fn hide_console(cmd: &mut Command) {
    with_priority(cmd, Priority::Normal);
}

/// No console window, at `priority`.
#[cfg(windows)]
pub(crate) fn with_priority(cmd: &mut Command, priority: Priority) {
    use std::os::windows::process::CommandExt;
    use windows::Win32::System::Threading as t;
    let class = match priority {
        Priority::Normal => 0,
        Priority::BelowNormal => t::BELOW_NORMAL_PRIORITY_CLASS.0,
        Priority::High => t::HIGH_PRIORITY_CLASS.0,
    };
    cmd.creation_flags(t::CREATE_NO_WINDOW.0 | class);
}

#[cfg(not(windows))]
pub(crate) fn hide_console(_cmd: &mut Command) {}

#[cfg(not(windows))]
pub(crate) fn with_priority(_cmd: &mut Command, _priority: Priority) {}

/// Reads a finished session's log (lossy UTF-8; empty when missing).
pub fn read_log(path: &Path) -> String {
    fs::read(path)
        .map(|b| String::from_utf8_lossy(&b).into_owned())
        .unwrap_or_default()
}
