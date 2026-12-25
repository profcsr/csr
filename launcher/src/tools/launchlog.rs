//! The launcher's own log: `%LOCALAPPDATA%\csr\logs\launcher.log`, one line
//! per step (the build folder checked, the pack's state, the prepare
//! decision and its progress, every variable and settings line written
//! before a start, the program's start, its end, what it left behind).
//!
//! Lines look like the engine's (`<time> INFO csr::<step>: <text>`), so the
//! Console page colours them the same way. Personal folders are never
//! written: `%LOCALAPPDATA%`, `%USERPROFILE%` and the others are written as
//! those words, the user and PC names as `%USERNAME%` and `%COMPUTERNAME%`.
//! The file is rotated at 1 MiB, five files kept (`launcher.log`,
//! `launcher.1.log` ... `launcher.4.log`). Nothing is written before
//! [`init`] (tests never touch the real file).

use std::collections::{HashMap, VecDeque};
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime};

use super::logs::Scrubber;
use crate::engine::frametimes::Score;
use crate::engine::native::{self, PackState, PackStatus};
use crate::engine::{Mode, Progress, Summary};
use crate::fsutil::{self, Stamp};

/// The file's name inside the logs folder.
pub const FILE: &str = "launcher.log";
/// Files kept: the current one and four older ones.
pub const KEEP_FILES: usize = 5;
/// A file is rotated when the next line would take it past this size.
pub const ROTATE_AT: u64 = 1 << 20;
/// Lines kept in memory (the file's last lines when it cannot be written).
const MEMORY: usize = 1000;
/// Lines "copy for help" takes from the end of the log.
const HELP_LINES: usize = 600;
/// How often a prepare run's progress is written.
pub const PROGRESS_EVERY: Duration = Duration::from_secs(10);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    Info,
    Warn,
    Error,
}

impl Level {
    fn word(self) -> &'static str {
        match self {
            Level::Info => "INFO",
            Level::Warn => "WARN",
            Level::Error => "ERROR",
        }
    }
}

/// An open launcher log.
pub struct Log {
    path: PathBuf,
    file: Option<File>,
    size: u64,
    rotate_at: u64,
    keep: usize,
    /// Personal folders and names to their `%VARIABLE%` words.
    paths: Scrubber,
    memory: VecDeque<String>,
}

impl Log {
    /// Opens (appends to) `path`, rotating it first when it is full.
    pub fn open(path: PathBuf, paths: Scrubber, rotate_at: u64, keep: usize) -> Self {
        if let Some(dir) = path.parent() {
            let _ = fs::create_dir_all(dir);
        }
        let size = fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
        let mut log = Self {
            path,
            file: None,
            size,
            rotate_at: rotate_at.max(1),
            keep: keep.max(1),
            paths,
            memory: VecDeque::new(),
        };
        if log.size >= log.rotate_at {
            log.rotate();
        }
        log.file = log.append();
        log
    }

    fn append(&self) -> Option<File> {
        OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)
            .ok()
    }

    fn rotate(&mut self) {
        // Closed first: Windows does not rename an open file.
        self.file = None;
        rotate_files(&self.path, self.keep);
        self.size = 0;
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Writes one line (the text's personal folders as their words).
    pub fn write(&mut self, level: Level, step: &str, text: &str) {
        let line = format_line(&Stamp::now(), level, step, &self.paths.scrub(text));
        let bytes = line.len() as u64 + 1;
        if self.size > 0 && self.size + bytes > self.rotate_at {
            self.rotate();
            self.file = self.append();
        }
        if let Some(f) = self.file.as_mut()
            && f.write_all(format!("{line}\n").as_bytes()).is_ok()
        {
            self.size += bytes;
        }
        self.memory.push_back(line);
        while self.memory.len() > MEMORY {
            self.memory.pop_front();
        }
    }

    /// The lines written since it was opened (the newest [`MEMORY`]).
    pub fn lines(&self) -> Vec<String> {
        self.memory.iter().cloned().collect()
    }
}

/// `launcher.log`, `launcher.1.log`, ...: the `index`th file of `path`.
pub fn rotated(path: &Path, index: usize) -> PathBuf {
    if index == 0 {
        path.to_path_buf()
    } else {
        path.with_extension(format!("{index}.log"))
    }
}

/// Moves each file one up (`.log` -> `.1.log` -> ...), the oldest of
/// `keep` going away.
fn rotate_files(path: &Path, keep: usize) {
    let _ = fs::remove_file(rotated(path, keep - 1));
    for i in (0..keep - 1).rev() {
        let from = rotated(path, i);
        if from.is_file() {
            let _ = fs::rename(&from, rotated(path, i + 1));
        }
    }
}

/// `2026-12-25 14:05:09 INFO csr::play: text` (one line: breaks become ` | `).
pub fn format_line(at: &Stamp, level: Level, step: &str, text: &str) -> String {
    let text = text
        .lines()
        .map(str::trim_end)
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join(" | ");
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02} {} csr::{step}: {text}",
        at.year,
        at.month,
        at.day,
        at.hour,
        at.minute,
        at.second,
        level.word()
    )
}

/// Personal folders and names as their `%VARIABLE%` words, from `get`
/// (the environment, or a test's table).
pub fn env_words(get: impl Fn(&str) -> Option<String>) -> Scrubber {
    let mut s = Scrubber::default();
    // Longest first is the scrubber's own order; on equal values the first
    // name wins (TEMP and TMP, COMPUTERNAME and USERDOMAIN).
    for k in [
        "LOCALAPPDATA",
        "APPDATA",
        "TEMP",
        "TMP",
        "OneDrive",
        "USERPROFILE",
        "USERNAME",
        "COMPUTERNAME",
        "USERDOMAIN",
    ] {
        if let Some(v) = get(k).filter(|v| !v.trim().is_empty()) {
            s.add(&v, &format!("%{k}%"));
        }
    }
    s
}

static LOG: Mutex<Option<Log>> = Mutex::new(None);

/// `%LOCALAPPDATA%\csr\logs\launcher.log` (`None`: Windows names no such folder).
pub fn default_path() -> Option<PathBuf> {
    native::own_home().map(|h| h.join("logs").join(FILE))
}

/// Opens the launcher log for this run and writes its first line.
pub fn init() {
    let Some(path) = default_path() else {
        return;
    };
    let words = env_words(|k| std::env::var(k).ok());
    if let Ok(mut g) = LOG.lock() {
        *g = Some(Log::open(path, words, ROTATE_AT, KEEP_FILES));
    }
    let exe = std::env::current_exe()
        .map(|p| p.display().to_string())
        .unwrap_or_default();
    info(
        "start",
        &format!("csr {} started from {exe}", env!("CARGO_PKG_VERSION")),
    );
}

/// The open log's file, else where it would be.
pub fn path() -> Option<PathBuf> {
    LOG.lock()
        .ok()
        .and_then(|g| g.as_ref().map(|l| l.path().to_path_buf()))
        .or_else(default_path)
}

pub fn write(level: Level, step: &str, text: &str) {
    if let Ok(mut g) = LOG.lock()
        && let Some(log) = g.as_mut()
    {
        log.write(level, step, text);
    }
}

pub fn info(step: &str, text: &str) {
    write(Level::Info, step, text);
}

pub fn warn(step: &str, text: &str) {
    write(Level::Warn, step, text);
}

pub fn error(step: &str, text: &str) {
    write(Level::Error, step, text);
}

/// The log's files that exist, newest first.
pub fn files() -> Vec<PathBuf> {
    let Some(p) = path() else {
        return Vec::new();
    };
    (0..KEEP_FILES)
        .map(|i| rotated(&p, i))
        .filter(|f| f.is_file())
        .collect()
}

/// "Copy for help": the log's last lines (with the file before when this
/// one is short), masked again with `scrubber` (the launcher's and the
/// game's folders too).
pub fn help_text(scrubber: &Scrubber) -> String {
    let mut lines: Vec<String> = Vec::new();
    for f in files().iter().take(2) {
        let text = String::from_utf8_lossy(&fs::read(f).unwrap_or_default()).into_owned();
        let mut these: Vec<String> = text.lines().map(str::to_string).collect();
        these.append(&mut lines);
        lines = these;
        if lines.len() >= HELP_LINES {
            break;
        }
    }
    if lines.is_empty()
        && let Ok(g) = LOG.lock()
        && let Some(log) = g.as_ref()
    {
        lines = log.lines();
    }
    let start = lines.len().saturating_sub(HELP_LINES);
    let body = lines[start..].join("\n");
    scrubber.scrub(&format!(
        "csr {} launcher log ({} lines; user, PC and folder names masked)\n{body}\n",
        env!("CARGO_PKG_VERSION"),
        lines.len() - start
    ))
}

/// True once per `every` for `key` (the first call too).
pub fn due(key: &'static str, every: Duration) -> bool {
    static LAST: Mutex<Vec<(&'static str, Instant)>> = Mutex::new(Vec::new());
    let Ok(mut last) = LAST.lock() else {
        return false;
    };
    let now = Instant::now();
    match last.iter_mut().find(|(k, _)| *k == key) {
        Some((_, at)) if now.duration_since(*at) < every => false,
        Some((_, at)) => {
            *at = now;
            true
        }
        None => {
            last.push((key, now));
            true
        }
    }
}

/// `1h 02m 03s`, `4m 05s`, `6s`.
pub fn duration_text(d: Duration) -> String {
    let s = d.as_secs();
    match (s / 3600, s % 3600 / 60, s % 60) {
        (0, 0, s) => format!("{s}s"),
        (0, m, s) => format!("{m}m {s:02}s"),
        (h, m, s) => format!("{h}h {m:02}m {s:02}s"),
    }
}

// ----- the steps -----------------------------------------------------------

/// The first 8 hex digits of a file's BLAKE3 hash, kept while its size and
/// time stay the same.
fn short_hash(path: &Path) -> Option<String> {
    type Seen = HashMap<PathBuf, (u64, Option<SystemTime>, String)>;
    static SEEN: Mutex<Option<Seen>> = Mutex::new(None);
    let meta = fs::metadata(path).ok()?;
    let (len, time) = (meta.len(), meta.modified().ok());
    if let Ok(g) = SEEN.lock()
        && let Some((l, t, h)) = g.as_ref().and_then(|m| m.get(path))
        && *l == len
        && *t == time
    {
        return Some(h.clone());
    }
    let mut hasher = blake3::Hasher::new();
    hasher.update_reader(File::open(path).ok()?).ok()?;
    let hash: String = hasher.finalize().to_hex().chars().take(8).collect();
    if let Ok(mut g) = SEEN.lock() {
        g.get_or_insert_with(HashMap::new)
            .insert(path.to_path_buf(), (len, time, hash.clone()));
    }
    Some(hash)
}

/// The build folder of `program`, checked (off the window's thread: hashes).
pub fn build(program: &Path) {
    if LOG.lock().map(|g| g.is_none()).unwrap_or(true) {
        return;
    }
    let program = program.to_path_buf();
    let _ = std::thread::Builder::new()
        .name("csr-log-build".into())
        .spawn(move || info("build", &build_line(&program)));
}

/// `bin <folder>: csr.exe 1a2b3c4d (12.0 MB), ... ; missing: ...`.
pub fn build_line(program: &Path) -> String {
    let one = |path: &Path, name: &str| match short_hash(path) {
        Some(h) => format!(
            "{name} {h} ({})",
            fsutil::human_size(fs::metadata(path).map(|m| m.len()).unwrap_or(0))
        ),
        None => format!("{name} unreadable"),
    };
    let check = native::check_build(program.parent().unwrap_or(Path::new("")));
    let found: Vec<String> = check
        .files
        .iter()
        .filter(|f| f.found)
        .map(|f| one(&check.bin.join(f.name), f.name))
        .collect();
    let missing: Vec<String> = check
        .files
        .iter()
        .filter(|f| !f.found)
        .map(|f| format!("{}{}", f.name, if f.needed { " (needed)" } else { "" }))
        .collect();
    let mut s = format!(
        "bin {}: {}",
        check.bin.display(),
        if found.is_empty() {
            "nothing".to_string()
        } else {
            found.join(", ")
        }
    );
    if !missing.is_empty() {
        s.push_str(&format!("; missing: {}", missing.join(", ")));
    }
    s.push_str(&format!(
        "; ready: {}{}",
        if check.ok() { "yes" } else { "no" },
        if check.can_make_pack {
            ", starter can make the pack"
        } else {
            ""
        }
    ));
    s
}

/// The render pack's state, as the starter said it.
pub fn pack(status: &Result<PackStatus, String>) {
    match status {
        Ok(s) => {
            let state = match s.pack {
                PackState::Ready => "ready",
                PackState::ByHand => "put there by hand",
                PackState::Missing => "missing",
                PackState::Other => "stale (made for another game build, card kind or step)",
            };
            let level = if s.ready { Level::Info } else { Level::Warn };
            write(
                level,
                "pack",
                &format!(
                    "pack {state}; kind {}; card {}; PC program {}; ready {}",
                    or_none(&s.kind),
                    or_none(&s.card),
                    if s.program { "present" } else { "missing" },
                    if s.ready { "yes" } else { "no" }
                ),
            );
        }
        Err(e) => warn("pack", &format!("the starter's status failed: {e}")),
    }
}

/// A making of the pack ended.
pub fn pack_made(failed: Option<&String>) {
    match failed {
        None => info("pack", "made"),
        Some(e) => error("pack", &format!("making failed: {e}")),
    }
}

fn or_none(s: &str) -> &str {
    if s.trim().is_empty() { "(none)" } else { s }
}

/// Whether a start prepares shaders first, and why.
pub fn prepare_decision(mode: Mode, ready: bool, stored: &str, current: &str, why: &str) {
    let key = format!(
        "prepared key {} vs needed {}",
        if stored.is_empty() { "(none)" } else { stored },
        current
    );
    let text = match (mode, ready) {
        (Mode::PrepareShaders, _) => format!("prepare asked for; {key}"),
        (_, true) => format!("{mode:?}: shaders ready ({key}: match)"),
        (_, false) => format!(
            "{mode:?}: shaders prepared first, then the start ({key}: differs; why: {})",
            or_none(why)
        ),
    };
    info("prepare", &text);
}

/// A prepare run's progress (written every [`PROGRESS_EVERY`]).
pub fn progress(p: &Progress) {
    if due("prepare.progress", PROGRESS_EVERY) {
        info("prepare", &format!("progress {}", progress_text(p)));
    }
}

fn progress_text(p: &Progress) -> String {
    let mut parts = Vec::new();
    if let Some(f) = p.fraction() {
        parts.push(format!("{:.1}%", f * 100.0));
    }
    if let Some((made, of)) = p.made {
        parts.push(format!("{made} of {of} pipelines"));
    }
    if let (Some(q), Some(r)) = (p.queued, p.remaining) {
        parts.push(format!("{r} of {q} still being made"));
    }
    if p.done {
        parts.push("done".into());
    }
    if p.short {
        parts.push("stopped short".into());
    }
    if parts.is_empty() {
        "(nothing read yet)".into()
    } else {
        parts.join(", ")
    }
}

/// The last start's variables, to write `old -> new` at the next.
static LAST_ENV: Mutex<Vec<(String, String)>> = Mutex::new(Vec::new());

/// The program was started: what, where, every variable (and how it
/// differs from the last start), the inherited ones cleared, its pid.
pub fn started(
    program: &Path,
    env: &[(String, String)],
    cleared: &[String],
    mode: Mode,
    pid: Option<u32>,
) {
    if LOG.lock().map(|g| g.is_none()).unwrap_or(true) {
        return;
    }
    let mut last = LAST_ENV.lock().map(|g| g.clone()).unwrap_or_default();
    for line in env_lines(env, &last) {
        info("env", &line);
    }
    if !cleared.is_empty() {
        info("env", &format!("cleared inherited: {}", cleared.join(", ")));
    }
    last = env.to_vec();
    if let Ok(mut g) = LAST_ENV.lock() {
        *g = last;
    }
    info(
        "run",
        &format!(
            "{mode:?}: started {} (pid {})",
            program.display(),
            pid.map(|p| p.to_string()).unwrap_or_else(|| "?".into())
        ),
    );
}

/// `K=V`, with `(was X)` / `(new)` against the last start, and the ones
/// gone since.
pub fn env_lines(env: &[(String, String)], last: &[(String, String)]) -> Vec<String> {
    let mut out: Vec<String> = env
        .iter()
        .map(|(k, v)| match last.iter().find(|(lk, _)| lk == k) {
            _ if last.is_empty() => format!("{k}={v}"),
            Some((_, old)) if old == v => format!("{k}={v}"),
            Some((_, old)) => format!("{k}: {old} -> {v}"),
            None => format!("{k}: (unset) -> {v}"),
        })
        .collect();
    out.extend(
        last.iter()
            .filter(|(k, _)| !env.iter().any(|(n, _)| n == k))
            .map(|(k, old)| format!("{k}: {old} -> (unset)")),
    );
    out
}

/// Lines of a settings file the launcher changed.
pub fn ini_changed(path: &Path, changes: &[(String, String, Option<String>, String)]) {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    for (section, key, old, new) in changes {
        let at = if section.is_empty() {
            String::new()
        } else {
            format!("[{section}] ")
        };
        info(
            "ini",
            &format!(
                "{name} {at}{key}: {} -> {new}",
                old.as_deref().unwrap_or("(none)")
            ),
        );
    }
}

/// The program ended: exit and time, the report's numbers, a prepare run's
/// result, and what it left behind (the engine's notes, Windows' record of
/// a crash).
pub fn ended(e: &Ended<'_>) {
    if LOG.lock().map(|g| g.is_none()).unwrap_or(true) {
        return;
    }
    let exit = match e.exit {
        Some(c) => format!("exit code {c}"),
        None => "no exit code".to_string(),
    };
    let failed = e.exit != Some(0) || e.summary.crashed();
    write(
        if failed && !e.stopped {
            Level::Warn
        } else {
            Level::Info
        },
        "run",
        &format!(
            "{:?} ended: {exit} after {}{}",
            e.mode,
            duration_text(e.duration),
            if e.stopped {
                " (stopped from the launcher)"
            } else {
                ""
            }
        ),
    );
    info("report", &report_line(e.summary, e.frames));
    if e.mode == Mode::PrepareShaders {
        let ok = e.exit == Some(0) && e.progress.done && !e.progress.short;
        write(
            if ok { Level::Info } else { Level::Warn },
            "prepare",
            &format!(
                "result {}: {}",
                if ok { "done" } else { "not done" },
                progress_text(e.progress)
            ),
        );
    }
    let markers = markers_line(e.logs);
    let left_marks = markers.is_some();
    write(
        if left_marks { Level::Warn } else { Level::Info },
        "crash",
        &markers.unwrap_or_else(|| "no safe-start note, no gpu-lost marker".into()),
    );
    if (failed || left_marks)
        && let Some(pid) = e.pid
    {
        let (name, window) = (
            e.program
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default(),
            e.duration + Duration::from_secs(180),
        );
        let _ = std::thread::Builder::new()
            .name("csr-log-wer".into())
            .spawn(move || windows_record(&name, pid, window));
    }
}

/// What [`ended`] reads of a finished session.
pub struct Ended<'a> {
    pub mode: Mode,
    pub program: &'a Path,
    pub pid: Option<u32>,
    pub exit: Option<i32>,
    pub duration: Duration,
    pub stopped: bool,
    pub summary: &'a Summary,
    pub frames: Option<&'a Score>,
    pub progress: &'a Progress,
    /// The folder of the program's log (its notes are there).
    pub logs: &'a Path,
}

/// The session report's numbers in one line.
pub fn report_line(s: &Summary, frames: Option<&Score>) -> String {
    let n1 = |v: Option<f32>| v.map(|x| format!("{x:.1}")).unwrap_or_else(|| "-".into());
    let mut out = format!(
        "{} frames in {} windows; avg {} fps, 1% low {}, p99 {} ms, longest {} ms",
        s.frames,
        s.windows,
        n1(s.avg_fps),
        n1(s.low1_fps),
        n1(s.p99_ms),
        n1(s.longest_ms)
    );
    if let Some(fps) = s.counted_fps() {
        out.push_str(&format!("; counted {fps:.1} fps"));
    }
    if let Some(fps) = s.shown_fps() {
        out.push_str(&format!(", shown {fps:.1} fps"));
    }
    if let Some(g) = s.all_gates() {
        out.push_str(&format!(
            "; gates G1-G6 {}/{}/{}/{}/{}/{}",
            g[0], g[1], g[2], g[3], g[4], g[5]
        ));
    }
    if let Some(fg) = s.fg {
        out.push_str(&format!(
            "; frame generation real {} generated {} dropped {} no receipt {}",
            fg.real, fg.generated, fg.dropped, fg.no_receipt
        ));
    }
    if let Some(f) = frames {
        out.push_str(&format!(
            "; frame times {} frames, avg {:.1} fps, 1% low {:.1}, 0.1% low {:.1}, longest {:.1} ms",
            f.frames, f.avg_fps, f.low1_fps, f.low01_fps, f.longest_ms
        ));
    }
    out.push_str(&format!(
        "; device removed {}, panicked {}",
        yes_no(s.device_removed),
        yes_no(s.panicked)
    ));
    if s.developer_mode {
        out.push_str("; Developer Mode on");
    }
    if let Some(line) = &s.crash_line {
        out.push_str(&format!("; crash line: {line}"));
    }
    out
}

fn yes_no(b: bool) -> &'static str {
    if b { "yes" } else { "no" }
}

/// The engine's notes in its logs folder (`None`: neither is there).
pub fn markers_line(logs: &Path) -> Option<String> {
    let mut parts = Vec::new();
    if let Some(n) = crate::engine::safenote::read(logs) {
        parts.push(format!(
            "safe-start.note: {:?}{}",
            n.reason,
            if n.when.is_empty() {
                String::new()
            } else {
                format!(" at {}", n.when)
            }
        ));
    }
    let marker = logs.join("gpu-lost.marker");
    if marker.is_file() {
        let first = fs::read(&marker)
            .map(|b| {
                String::from_utf8_lossy(&b[..b.len().min(400)])
                    .lines()
                    .next()
                    .unwrap_or_default()
                    .trim()
                    .to_string()
            })
            .unwrap_or_default();
        parts.push(format!("gpu-lost.marker: {}", or_none(&first)));
    }
    (!parts.is_empty()).then(|| parts.join("; "))
}

/// Windows' "Application Error" record of `program`'s process `pid`, when
/// the Application log has one from the last `window` (read with
/// `wevtutil`, no window shown).
fn windows_record(program: &str, pid: u32, window: Duration) {
    let text = query_app_errors(window);
    match text.as_deref().map(|t| app_error_of(t, program, pid)) {
        Some(Some(line)) => warn("crash", &format!("Windows recorded: {line}")),
        Some(None) => info(
            "crash",
            &format!("Windows has no Application Error record of {program} (pid {pid})"),
        ),
        None => info("crash", "the Windows Application log could not be read"),
    }
}

#[cfg(windows)]
fn query_app_errors(window: Duration) -> Option<String> {
    let root = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
    let exe = PathBuf::from(root).join("System32").join("wevtutil.exe");
    let ms = window.as_millis().min(u128::from(u32::MAX));
    let query = format!(
        "/q:*[System[Provider[@Name='Application Error'] and TimeCreated[timediff(@SystemTime) <= {ms}]]]"
    );
    let mut cmd = std::process::Command::new(exe);
    cmd.args(["qe", "Application", &query, "/c:10", "/rd:true", "/f:text"])
        .stdin(std::process::Stdio::null());
    crate::engine::session::hide_console(&mut cmd);
    let out = cmd.output().ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

#[cfg(not(windows))]
fn query_app_errors(_window: Duration) -> Option<String> {
    None
}

/// From `wevtutil`'s text: the record whose faulting process is `pid` and
/// application `program`, as one line of its fault's facts (never the
/// record's user or computer lines).
pub fn app_error_of(text: &str, program: &str, pid: u32) -> Option<String> {
    const FACTS: [&str; 5] = [
        "Faulting application name:",
        "Faulting module name:",
        "Exception code:",
        "Fault offset:",
        "Faulting module path:",
    ];
    for event in text.split("Event[").skip(1) {
        let field = |label: &str| {
            event
                .lines()
                .find_map(|l| l.trim().strip_prefix(label).map(|v| v.trim().to_string()))
        };
        let Some(id) = field("Faulting process id:") else {
            continue;
        };
        let id = u32::from_str_radix(id.trim_start_matches("0x").trim_start_matches("0X"), 16)
            .or_else(|_| id.parse());
        let named = field("Faulting application name:").is_some_and(|n| {
            n.to_ascii_lowercase()
                .starts_with(&program.to_ascii_lowercase())
        });
        if id != Ok(pid) || !named {
            continue;
        }
        let when = field("Date:").unwrap_or_default();
        let facts: Vec<String> = FACTS
            .iter()
            .filter_map(|label| {
                field(label).map(|v| format!("{} {v}", label.trim_end_matches(':')))
            })
            .collect();
        return Some(format!("{when} {}", facts.join("; ")).trim().to_string());
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fsutil::test_dir;

    fn words() -> Scrubber {
        let table = [
            ("LOCALAPPDATA", "Q:\\Users\\Jane.Doe\\AppData\\Local"),
            ("APPDATA", "Q:\\Users\\Jane.Doe\\AppData\\Roaming"),
            ("TEMP", "Q:\\Users\\Jane.Doe\\AppData\\Local\\Temp"),
            ("TMP", "Q:\\Users\\Jane.Doe\\AppData\\Local\\Temp"),
            ("USERPROFILE", "Q:\\Users\\Jane.Doe"),
            ("USERNAME", "Jane.Doe"),
            ("COMPUTERNAME", "JANES-RIG"),
            ("USERDOMAIN", "JANES-RIG"),
        ];
        env_words(|k| {
            table
                .iter()
                .find(|(n, _)| *n == k)
                .map(|(_, v)| v.to_string())
        })
    }

    #[test]
    fn personal_folders_become_their_words() {
        let s = words();
        let out = s.scrub(
            "log q:\\users\\jane.doe\\AppData\\Local\\csr\\logs\\play.log, temp \
             Q:/Users/Jane.Doe/AppData/Local/Temp/x, home Q:\\Users\\Jane.Doe\\Desktop, \
             roaming Q:\\Users\\Jane.Doe\\AppData\\Roaming\\y, user Jane.Doe on JANES-RIG, \
             other C:\\Users\\Bob\\z",
        );
        assert!(out.contains("%LOCALAPPDATA%\\csr\\logs\\play.log"), "{out}");
        assert!(out.contains("%TEMP%/x"), "{out}");
        assert!(out.contains("%USERPROFILE%\\Desktop"), "{out}");
        assert!(out.contains("%APPDATA%\\y"), "{out}");
        assert!(out.contains("user %USERNAME% on %COMPUTERNAME%"), "{out}");
        assert!(!out.to_ascii_lowercase().contains("jane"), "{out}");
        assert!(!out.contains("Bob"), "{out}");
    }

    #[test]
    fn lines_are_written_with_the_words_and_on_one_line() {
        let dir = test_dir("launchlog-write");
        let path = dir.join(FILE);
        let mut log = Log::open(path.clone(), words(), ROTATE_AT, KEEP_FILES);
        log.write(
            Level::Warn,
            "env",
            "LOG_FILE=Q:\\Users\\Jane.Doe\\AppData\\Local\\csr\\logs\\play.log\nsecond",
        );
        let text = fs::read_to_string(&path).unwrap();
        assert_eq!(text.lines().count(), 1, "{text}");
        assert!(
            text.contains(" WARN csr::env: LOG_FILE=%LOCALAPPDATA%\\csr\\logs\\play.log | second"),
            "{text}"
        );
        assert!(!text.contains("Jane"));
        assert_eq!(log.lines().len(), 1);
        // The Console page's colours read the level word.
        assert_eq!(
            crate::engine::tail::level_of(text.lines().next().unwrap()),
            crate::engine::tail::Level::Warn
        );
    }

    #[test]
    fn rotation_keeps_five_files() {
        let dir = test_dir("launchlog-rotate");
        let path = dir.join(FILE);
        // Small files: each line takes one over the limit.
        let mut log = Log::open(path.clone(), Scrubber::default(), 60, KEEP_FILES);
        for i in 0..12 {
            log.write(
                Level::Info,
                "t",
                &format!("line number {i:02} padded to be long"),
            );
        }
        drop(log);
        let names: Vec<PathBuf> = (0..KEEP_FILES).map(|i| rotated(&path, i)).collect();
        assert_eq!(names[1].file_name().unwrap(), "launcher.1.log");
        for n in &names {
            assert!(n.is_file(), "{} missing", n.display());
        }
        assert!(!rotated(&path, KEEP_FILES).exists(), "a sixth file");
        // Newest in the current file, older ones up the chain.
        assert!(
            fs::read_to_string(&names[0])
                .unwrap()
                .contains("line number 11")
        );
        assert!(
            fs::read_to_string(&names[4])
                .unwrap()
                .contains("line number 07")
        );
        // A full file is rotated when it is opened again.
        fs::write(&path, vec![b'x'; 100]).unwrap();
        let log = Log::open(path.clone(), Scrubber::default(), 60, KEEP_FILES);
        assert_eq!(fs::metadata(log.path()).map(|m| m.len()).unwrap_or(0), 0);
        assert_eq!(fs::read(&names[1]).unwrap().len(), 100);
    }

    #[test]
    fn env_lines_show_old_and_new() {
        let e = |p: &[(&str, &str)]| -> Vec<(String, String)> {
            p.iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect()
        };
        assert_eq!(env_lines(&e(&[("A", "1")]), &[]), ["A=1"]);
        let lines = env_lines(
            &e(&[("A", "1"), ("B", "2"), ("C", "3")]),
            &e(&[("A", "1"), ("B", "0"), ("D", "4")]),
        );
        assert_eq!(
            lines,
            ["A=1", "B: 0 -> 2", "C: (unset) -> 3", "D: 4 -> (unset)"]
        );
    }

    #[test]
    fn windows_record_is_found_by_pid_and_name() {
        let text = "Event[0]\n  Log Name: Application\n  Source: Application Error\n  \
            Date: 2026-12-25T03:50:08.4180000Z\n  User Name: PC\\Jane\n  Computer: PC\n  Description: \n\
            Faulting application name: csr.exe, version: 0.0.0.0, time stamp: 0x6af783d4\n\
            Faulting module name: csr_native.dll, version: 0.0.0.0\n\
            Exception code: 0xc0000005\nFault offset: 0x00000000056abfa5\n\
            Faulting process id: 0x467C\nFaulting module path: D:\\x\\bin\\csr_native.dll\n\
            Event[1]\n  Date: 2026-12-25T03:00:00Z\nFaulting application name: other.exe\nFaulting process id: 0x10\n";
        let line = app_error_of(text, "csr.exe", 0x467C).unwrap();
        assert!(line.starts_with("2026-12-25T03:50:08"), "{line}");
        assert!(line.contains("Exception code 0xc0000005"), "{line}");
        assert!(
            line.contains("Faulting module name csr_native.dll"),
            "{line}"
        );
        assert!(
            !line.contains("Jane") && !line.contains("Computer"),
            "{line}"
        );
        assert_eq!(app_error_of(text, "csr.exe", 0x10), None);
        assert_eq!(app_error_of(text, "csr.exe", 1), None);
        assert_eq!(app_error_of("garbage", "csr.exe", 1), None);
    }

    #[test]
    fn markers_and_durations() {
        let dir = test_dir("launchlog-markers");
        assert_eq!(markers_line(&dir), None);
        fs::write(
            dir.join("safe-start.note"),
            "reason=device-lost\nwhen=2026-12-24T10:00:00Z\n",
        )
        .unwrap();
        fs::write(dir.join("gpu-lost.marker"), "the card's device was lost\n").unwrap();
        let m = markers_line(&dir).unwrap();
        assert!(m.contains("DeviceLost at 2026-12-24T10:00:00Z"), "{m}");
        assert!(
            m.contains("gpu-lost.marker: the card's device was lost"),
            "{m}"
        );
        assert_eq!(duration_text(Duration::from_secs(6)), "6s");
        assert_eq!(duration_text(Duration::from_secs(245)), "4m 05s");
        assert_eq!(duration_text(Duration::from_secs(3723)), "1h 02m 03s");
    }

    #[test]
    fn due_is_once_per_period() {
        assert!(due("test.due", Duration::from_secs(60)));
        assert!(!due("test.due", Duration::from_secs(60)));
        assert!(due("test.due.zero", Duration::ZERO));
        assert!(due("test.due.zero", Duration::ZERO));
    }
}
