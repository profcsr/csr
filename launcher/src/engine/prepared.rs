//! The native program's prepared pipelines, kept as the build's own start
//! scripts keep them (`PLAY.cmd`, `PRECOMPILE.cmd`): `bin\prepared.id` holds
//! the SHA-256 of the program, its library, `render.pack`, its key, the
//! engine's list `render.pipelines` and the D3D12 runtime, in that order, in
//! capitals, one space apart. While it says what the files are now, every
//! pipeline is compiled and play starts without compiling; either the
//! launcher or the scripts may have written it.
//!
//! Prepared again (the file is no proof any more):
//! - after a lost device: `gpu-lost.marker` (the program writes it beside its
//!   log) is newer than `prepared.id`, or a session of the launcher lost it;
//! - after AMD's driver lost its own cache: a session's log says so (the
//!   program then takes away what says that all is finished).
//!
//! The compile-only run (`HUSTLER_PC_RENDER_COMPILE=<threads>`) is stopped
//! by ending it: what is compiled is written as it goes and stays.

use std::collections::HashMap;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::SystemTime;

use sha2::{Digest, Sha256};

use super::env::Why;
use super::logparse::Progress;
use super::native::{self, words};

/// The prepared state's file, beside the program.
pub const ID_FILE: &str = "prepared.id";
/// The program's mark of a lost device, beside its log.
pub const MARKER: &str = "gpu-lost.marker";
/// The logs of play sessions a lost AMD driver cache is read from: the
/// launcher's and the start scripts' (`HUSTLER_LOG_FILE=...\csr.log`).
pub const PLAY_LOGS: [&str; 2] = ["play.log", "csr.log"];

/// The files `prepared.id` hashes, in its order.
pub fn id_files(program: &Path) -> Vec<PathBuf> {
    let dir = program.parent().unwrap_or(Path::new(""));
    vec![
        program.to_path_buf(),
        native::library_target(program),
        dir.join(native::PACK),
        dir.join(native::PACK_KEY),
        dir.join(native::PIPELINES),
        native::d3d12_core(program),
    ]
}

pub fn id_path(program: &Path) -> PathBuf {
    program.parent().unwrap_or(Path::new("")).join(ID_FILE)
}

type Seen = (u64, Option<SystemTime>);

fn seen(path: &Path) -> Option<Seen> {
    let m = std::fs::metadata(path).ok()?;
    Some((m.len(), m.modified().ok()))
}

/// The SHA-256 of a file in capitals, as PowerShell's `Get-FileHash` says
/// it. Kept by size and time: a 1.5 GB pack is read once.
pub fn sha256(path: &Path) -> io::Result<String> {
    static KEPT: OnceLock<Mutex<HashMap<PathBuf, (Seen, String)>>> = OnceLock::new();
    let kept = KEPT.get_or_init(Default::default);
    let now = seen(path).ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "no file"))?;
    if let Some((s, h)) = kept.lock().ok().and_then(|k| k.get(path).cloned())
        && s == now
    {
        return Ok(h);
    }
    let mut f = std::fs::File::open(path)?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    let hex: String = h.finalize().iter().map(|b| format!("{b:02X}")).collect();
    if let Ok(mut k) = kept.lock() {
        k.insert(path.to_path_buf(), (now, hex.clone()));
    }
    Ok(hex)
}

/// The line `prepared.id` holds for these files now (a missing one is `-`:
/// the scripts start nothing without it, so it never matches theirs).
pub fn id_line(files: &[PathBuf]) -> String {
    files
        .iter()
        .map(|f| sha256(f).unwrap_or_else(|_| "-".into()))
        .collect::<Vec<_>>()
        .join(" ")
}

/// What is known of the prepared pipelines.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Prepared {
    /// The line for the files as they are now.
    pub now: String,
    /// What `prepared.id` says (`None`: no file).
    pub was: Option<String>,
    /// A device was lost since it was written.
    pub device_lost: bool,
    /// AMD's driver lost its cache since it was written.
    pub cache_lost: bool,
    /// What was looked at, to tell when to look again.
    stamp: Vec<(PathBuf, Option<Seen>)>,
}

impl Prepared {
    /// `prepared.id` says what the files are now.
    pub fn matches(&self) -> bool {
        self.was.as_deref().map(str::trim) == Some(self.now.as_str())
    }
    /// Every pipeline is compiled for these files.
    pub fn ok(&self) -> bool {
        self.matches() && !self.device_lost && !self.cache_lost
    }
    /// A file it was made from changed since.
    pub fn stale(&self) -> bool {
        self.stamp.iter().any(|(p, s)| seen(p) != *s)
    }
}

/// What is looked at again and again: the hashed files, `prepared.id`, and
/// in each of `logs` the device mark. (Not the play logs: one a running game
/// writes would make every look stale. They are read at each look.)
fn watched(program: &Path, logs: &[PathBuf]) -> Vec<PathBuf> {
    let mut out = id_files(program);
    out.push(id_path(program));
    out.extend(logs.iter().map(|d| d.join(MARKER)));
    out
}

/// Looks at the prepared state of `program` (blocking: it may hash the pack
/// once). `logs`: the folders the program's logs and marks are in.
pub fn check(program: &Path, logs: &[PathBuf]) -> Prepared {
    let paths = watched(program, logs);
    let stamp: Vec<_> = paths.iter().map(|p| (p.clone(), seen(p))).collect();
    let id = id_path(program);
    let was = std::fs::read_to_string(&id)
        .ok()
        .map(|t| t.trim().to_string());
    let written = seen(&id).and_then(|s| s.1);
    let newer = |p: &Path| match (seen(p).and_then(|s| s.1), written) {
        (Some(t), Some(w)) => t > w,
        _ => false,
    };
    let device_lost = logs.iter().any(|d| newer(&d.join(MARKER)));
    let cache_lost = logs.iter().any(|d| {
        PLAY_LOGS.iter().any(|l| {
            let p = d.join(l);
            newer(&p) && says_cache_lost(&super::read_log(&p))
        })
    });
    Prepared {
        now: id_line(&id_files(program)),
        was,
        device_lost,
        cache_lost,
        stamp,
    }
}

/// A log says AMD's driver lost what the kept pipelines name.
pub fn says_cache_lost(log: &str) -> bool {
    log.contains(words::AMD_CACHE_LOST)
}

/// Writes `prepared.id` for the files as they are now (as `PLAY.cmd` does).
pub fn write_id(program: &Path) -> io::Result<String> {
    let line = id_line(&id_files(program));
    std::fs::write(id_path(program), format!("{line}\r\n"))?;
    Ok(line)
}

/// Takes `prepared.id` away: the launcher and the scripts compile again
/// before the next play.
pub fn forget(program: &Path) -> io::Result<()> {
    match std::fs::remove_file(id_path(program)) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

/// Whether play may start without compiling. `exact`: the launcher's own
/// record (the files by size and time, the shader-keyed options, the
/// driver) is the current one; `why`: else what differs; `keyed_now`: a
/// shader-keyed option is on now. With `prepared.id` right, a record that
/// differs only in the files (which the id hashes exactly) is right too, and
/// with no record at all (the scripts prepared) so is a start without
/// shader-keyed options.
pub fn native_ready(
    prepared: Option<&Prepared>,
    exact: bool,
    why: &[Why],
    keyed_now: bool,
) -> bool {
    if !prepared.is_some_and(Prepared::ok) {
        return false;
    }
    exact
        || (!why.is_empty() && why.iter().all(|w| *w == Why::Engine))
        || (why == [Why::First] && !keyed_now)
}

/// The one decision whether play may start without compiling, with what it
/// went by (for the launcher's own log): the stored key and the needed one
/// (`prepared.id`'s line and the files' line now), and why.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Decision {
    pub ready: bool,
    pub stored: String,
    pub needed: String,
    /// A short reason in English words (log only): `prepared`, `no prepared.id`,
    /// `files changed`, `device lost since`, `driver cache lost since`,
    /// `options or driver changed`, `not looked at yet`, ...
    pub reason: &'static str,
}

/// [`Decision`] for the native program (see [`native_ready`]).
pub fn decide_native(
    prepared: Option<&Prepared>,
    exact: bool,
    why: &[Why],
    keyed_now: bool,
) -> Decision {
    let ready = native_ready(prepared, exact, why, keyed_now);
    let (stored, needed) = prepared.map_or((String::new(), String::new()), |p| {
        (p.was.clone().unwrap_or_default(), p.now.clone())
    });
    let reason = match prepared {
        _ if ready => "prepared",
        None => "not looked at yet",
        Some(p) if p.was.is_none() => "no prepared.id",
        Some(p) if !p.matches() => "files changed",
        Some(p) if p.device_lost => "device lost since",
        Some(p) if p.cache_lost => "driver cache lost since",
        Some(_) if why == [Why::First] => "shader-keyed options on, prepared without them",
        Some(_) => "options or driver changed",
    };
    Decision {
        ready,
        stored,
        needed,
        reason,
    }
}

/// How a compile-only run ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PrepareEnd {
    /// Every pipeline is compiled.
    Done,
    /// A first start with no list yet: compute is compiled; what draws is
    /// listed in the first session and compiled at the next prepare.
    FirstStart,
    /// The player stopped it: what was compiled is kept.
    Stopped,
    /// It ended with pipelines not compiled.
    Short,
    /// The program ended without its last line (a crash, or ended from outside).
    CompilerStopped(Option<i32>),
    /// The card's device was lost.
    DeviceLost,
}

impl PrepareEnd {
    /// Play may start after it.
    pub fn playable(self) -> bool {
        matches!(self, Self::Done | Self::FirstStart)
    }
    /// The text key of its result.
    pub fn text_key(self) -> &'static str {
        match self {
            Self::Done => "prep.end.done",
            Self::FirstStart => "prep.end.first",
            Self::Stopped => "prep.end.stopped",
            Self::Short => "prep.end.short",
            Self::CompilerStopped(_) => "prep.end.compiler",
            Self::DeviceLost => "prep.end.device",
        }
    }
}

/// How the run ended, from its exit code, its log's progress, whether the
/// log told of a lost device, and whether the player stopped it.
pub fn prepare_end(
    exit: Option<i32>,
    p: &Progress,
    device_lost: bool,
    stopped: bool,
) -> PrepareEnd {
    if device_lost {
        PrepareEnd::DeviceLost
    } else if stopped {
        PrepareEnd::Stopped
    } else if p.done && exit == Some(0) {
        PrepareEnd::Done
    } else if p.short && p.first_start && exit == Some(0) {
        PrepareEnd::FirstStart
    } else if p.short && exit == Some(0) {
        PrepareEnd::Short
    } else {
        PrepareEnd::CompilerStopped(exit)
    }
}

/// How many threads compile.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Threads {
    /// All of the processor's but two, at normal priority: the PC stays usable.
    #[default]
    AllButTwo,
    /// Every one, at high priority: only when nobody plays meanwhile.
    All,
}

impl Threads {
    /// The compile-only switch's value (`1`: the program's "all but two").
    pub fn value(self, logical: usize) -> String {
        match (self, logical) {
            (Self::AllButTwo, _) => "1".into(),
            (Self::All, 0 | 1) => "one".into(),
            (Self::All, n) => n.to_string(),
        }
    }
    /// So many threads compile.
    pub fn count(self, logical: usize) -> usize {
        match self {
            Self::AllButTwo => logical.saturating_sub(2).max(1),
            Self::All => logical.max(1),
        }
    }
    pub fn priority(self) -> super::session::Priority {
        match self {
            Self::AllButTwo => super::session::Priority::Normal,
            Self::All => super::session::Priority::High,
        }
    }
}

/// The processor's logical threads.
pub fn logical() -> usize {
    std::thread::available_parallelism().map_or(4, |n| n.get())
}

/// Sets the compile-only switch of a start's environment to `threads`.
pub fn set_threads(env: &mut [(String, String)], threads: Threads) {
    for (k, v) in env.iter_mut() {
        if k == native::COMPILE {
            *v = threads.value(logical());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fsutil::test_dir;

    fn build(dir: &Path) -> PathBuf {
        std::fs::create_dir_all(dir.join("D3D12")).unwrap();
        for (f, b) in [
            ("csr.exe", "a"),
            ("csr_native.dll", "b"),
            ("render.pack", "c"),
            ("render.pack.key", "d"),
            ("render.pipelines", "e"),
            ("D3D12\\D3D12Core.dll", "f"),
        ] {
            std::fs::write(dir.join(f), b).unwrap();
        }
        dir.join("csr.exe")
    }

    #[test]
    fn the_id_is_the_scripts_hash_set() {
        let dir = test_dir("prepared-id");
        let program = build(&dir.join("bin"));
        let names: Vec<String> = id_files(&program)
            .iter()
            .map(|p| {
                p.strip_prefix(dir.join("bin"))
                    .unwrap()
                    .display()
                    .to_string()
            })
            .collect();
        assert_eq!(
            names,
            [
                "csr.exe",
                "csr_native.dll",
                "render.pack",
                "render.pack.key",
                "render.pipelines",
                "D3D12\\D3D12Core.dll"
            ]
        );
        // Get-FileHash's form: SHA-256 in capitals ("a").
        assert_eq!(
            sha256(&program).unwrap(),
            "CA978112CA1BBDCAFAC231B39A23DC4DA786EFF8147C4E72B9807785AFEE48BB"
        );
        let logs = dir.join("logs");
        std::fs::create_dir_all(&logs).unwrap();
        let p = check(&program, std::slice::from_ref(&logs));
        assert!(p.was.is_none() && !p.ok());
        assert_eq!(p.now.split(' ').count(), 6);
        // Written as PLAY.cmd writes it (`echo %NOW%`), read back as it reads it.
        let line = write_id(&program).unwrap();
        assert_eq!(line, p.now);
        let text = std::fs::read_to_string(id_path(&program)).unwrap();
        assert_eq!(text, format!("{line}\r\n"));
        assert!(p.stale(), "prepared.id was written since");
        let p = check(&program, std::slice::from_ref(&logs));
        assert!(p.ok() && !p.stale());
        // Another pack: not prepared.
        std::fs::write(dir.join("bin").join("render.pack"), "cc").unwrap();
        assert!(p.stale());
        let q = check(&program, std::slice::from_ref(&logs));
        assert!(!q.matches());
        // A play log being written is no change of what was prepared.
        std::fs::write(logs.join("csr.log"), "INFO a line\n").unwrap();
        assert!(!q.stale());
        // A missing file never matches the scripts' line.
        std::fs::remove_file(dir.join("bin").join("render.pipelines")).unwrap();
        assert!(id_line(&id_files(&program)).contains(" - "));
        forget(&program).unwrap();
        forget(&program).unwrap();
        assert!(!id_path(&program).exists());
    }

    #[test]
    fn a_lost_device_or_driver_cache_after_it_prepares_again() {
        let dir = test_dir("prepared-lost");
        let program = build(&dir.join("bin"));
        let logs = dir.join("logs");
        std::fs::create_dir_all(&logs).unwrap();
        // A mark from before the prepare counts for nothing.
        std::fs::write(logs.join(MARKER), "lost\n").unwrap();
        std::thread::sleep(std::time::Duration::from_millis(30));
        write_id(&program).unwrap();
        let logs_v = vec![logs.clone()];
        assert!(check(&program, &logs_v).ok());
        std::thread::sleep(std::time::Duration::from_millis(30));
        std::fs::write(logs.join(MARKER), "lost again\n").unwrap();
        let p = check(&program, &logs_v);
        assert!(p.matches() && p.device_lost && !p.ok());
        std::fs::remove_file(logs.join(MARKER)).unwrap();
        // The driver's cache: a play log since that says so.
        std::fs::write(
            logs.join("csr.log"),
            "INFO x: 128 made from disk, all fast\n",
        )
        .unwrap();
        assert!(check(&program, &logs_v).ok());
        std::fs::write(
            logs.join("csr.log"),
            "WARN csr_pc::render::amdcache: PC renderer: AMD driver cache check: the driver's own cache no longer has what the kept pipelines name (128 made from disk: 9 took 50 ms or longer)\n",
        )
        .unwrap();
        let p = check(&program, &logs_v);
        assert!(p.cache_lost && !p.ok());
    }

    #[test]
    fn readiness_follows_the_id_and_the_launchers_record() {
        let dir = test_dir("prepared-ready");
        let program = build(&dir.join("bin"));
        write_id(&program).unwrap();
        let p = check(&program, &[]);
        let ok = Some(&p);
        assert!(native_ready(ok, true, &[], false));
        // The files changed since the launcher's record, and the id was written for the new ones.
        assert!(native_ready(ok, false, &[Why::Engine], false));
        // An option or the driver differs: compiled again.
        assert!(!native_ready(ok, false, &[Why::Engine, Why::Driver], false));
        assert!(!native_ready(ok, false, &[Why::Option("x")], false));
        // The scripts prepared (no record): fine without shader-keyed options.
        assert!(native_ready(ok, false, &[Why::First], false));
        assert!(!native_ready(ok, false, &[Why::First], true));
        // Without a right id nothing is ready, whatever the record says.
        assert!(!native_ready(None, true, &[], false));
        std::fs::write(dir.join("bin").join("csr.exe"), "new").unwrap();
        let q = check(&program, &[]);
        assert!(!native_ready(Some(&q), true, &[], false));
        // One decision, with what it went by.
        let d = decide_native(Some(&q), true, &[], false);
        assert!(!d.ready && d.reason == "files changed" && d.stored == p.now && d.needed == q.now);
        assert_eq!(
            decide_native(None, true, &[], false).reason,
            "not looked at yet"
        );
        assert!(decide_native(Some(&p), false, &[Why::First], false).ready);
        assert_eq!(
            decide_native(Some(&p), false, &[Why::First], true).reason,
            "shader-keyed options on, prepared without them"
        );
    }

    #[test]
    fn the_runs_end_is_told_apart() {
        let mut p = Progress::default();
        assert_eq!(
            prepare_end(Some(0), &p, false, false),
            PrepareEnd::CompilerStopped(Some(0)),
            "no last line: the compiler stopped"
        );
        assert_eq!(prepare_end(None, &p, false, true), PrepareEnd::Stopped);
        assert_eq!(
            prepare_end(Some(1), &p, true, false),
            PrepareEnd::DeviceLost
        );
        p.short = true;
        assert_eq!(prepare_end(Some(0), &p, false, false), PrepareEnd::Short);
        p.first_start = true;
        assert_eq!(
            prepare_end(Some(0), &p, false, false),
            PrepareEnd::FirstStart
        );
        assert!(PrepareEnd::FirstStart.playable());
        p = Progress {
            done: true,
            ..Default::default()
        };
        assert_eq!(prepare_end(Some(0), &p, false, false), PrepareEnd::Done);
        assert_eq!(
            prepare_end(Some(3), &p, false, false),
            PrepareEnd::CompilerStopped(Some(3))
        );
        assert!(PrepareEnd::Done.playable());
        for e in [
            PrepareEnd::Stopped,
            PrepareEnd::Short,
            PrepareEnd::CompilerStopped(None),
            PrepareEnd::DeviceLost,
        ] {
            assert!(!e.playable(), "{e:?}");
        }
    }

    #[test]
    fn threads_are_all_but_two_or_all() {
        assert_eq!(Threads::default(), Threads::AllButTwo);
        assert_eq!(Threads::AllButTwo.value(12), "1");
        assert_eq!(Threads::AllButTwo.count(12), 10);
        assert_eq!(Threads::AllButTwo.count(2), 1);
        assert_eq!(Threads::All.value(12), "12");
        assert_eq!(Threads::All.value(1), "one");
        assert_eq!(Threads::All.count(12), 12);
        assert_eq!(
            Threads::All.priority(),
            crate::engine::session::Priority::High
        );
        let name = native::COMPILE.to_string();
        let mut env = vec![(name.clone(), "1".to_string()), ("X".into(), "1".into())];
        set_threads(&mut env, Threads::All);
        assert_eq!(env[0], (name, logical().to_string()));
        assert_eq!(env[1].1, "1");
    }
}
