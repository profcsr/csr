//! The native renderer's files made on the player's PC: the offline starter
//! (`csr-starter.exe`, beside the program) asked for its state and run to
//! make the PC program and `render.pack` from the player's own game files.
//! With csr's own pack maker beside the program (`csr-pack.exe`: our
//! translator, larp's shader fixes), the pack is made by it instead, for the
//! card kind of this PC (`amd-64-rdna2`, ...), and its key
//! (`render.pack.key`: the translator's digest, its switches, the card)
//! tells a stale pack; the PC program is then made by the native tool
//! (`csr-native.exe pc-program`), and the starter's note
//! (`render.pack.from`) is written in its own form.
//!
//! Rules: it runs offline and only on this PC; it reads the game's folder
//! and writes only into the program's; a pack is never downloaded. The
//! making is resumable, so a stop loses nothing that was made. Its output is
//! kept in `logs\pack.log`.

use std::ffi::OsString;
use std::io::{self, BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Instant;

use super::native::{self, OurPack, PackStatus};
use super::session::Priority;

/// The starter's exit code for "not ready" (`status`).
const NOT_READY: i32 = 3;

/// Its words for an error (`csr-starter: <why>` on its error output).
const ERROR: &str = "csr-starter: ";

/// `csr-starter status`: the card, its pack kind, and whether the PC program
/// and the pack are there for this game build. Blocking (it reads the
/// game's executable once): run it off the window's thread.
pub fn status(starter: &Path, game: &Path, folder: &Path) -> Result<PackStatus, String> {
    starter_status(starter, game, folder)
}

/// The switches csr-pack's key and making read: the shader-keyed options'
/// `LARP_*` variables (it keys only those its translator reads).
pub type Switches = Vec<(String, String)>;

/// [`status`], and with csr's own maker (`packer`) what its key says: the
/// card kind (`asked`, else this card's), the key a pack made now would
/// have, the key and note beside the pack.
pub fn status_with(
    starter: &Path,
    game: &Path,
    folder: &Path,
    packer: Option<&Path>,
    asked: Option<&str>,
    switches: &[(String, String)],
) -> Result<PackStatus, String> {
    let s = starter_status(starter, game, folder)?;
    let Some(packer) = packer else {
        return Ok(s);
    };
    let card = match asked {
        Some(a) => native::pack_card_asked(a)
            .ok_or_else(|| format!("CSR_PACK_CARD={a} is no card kind of csr-pack"))?,
        None => native::pack_card(&s.kind, &s.card).ok_or_else(|| {
            format!(
                "{}: not a card csr's native renderer supports (RX 6000-9000 or RTX)",
                s.card
            )
        })?,
    };
    let key = key_of(packer, &card, switches)?;
    let read = |name: &str| {
        std::fs::read_to_string(folder.join(name))
            .ok()
            .map(|t| t.trim().to_string())
    };
    let bytes = std::fs::metadata(folder.join(native::PACK)).map_or(0, |m| m.len());
    let ours = OurPack {
        card,
        key,
        file_key: read(native::PACK_KEY),
        note: read(native::PACK_NOTE),
    };
    Ok(native::with_ours(s, ours, bytes))
}

/// `csr-pack --key --card <card>`: the key a pack made now would have.
pub fn key_of(packer: &Path, card: &str, switches: &[(String, String)]) -> Result<String, String> {
    let mut cmd = Command::new(packer);
    cmd.arg("--key")
        .arg("--card")
        .arg(card)
        .stdin(Stdio::null());
    if let Some(dir) = packer.parent() {
        cmd.current_dir(dir);
    }
    clear_env(&mut cmd);
    cmd.envs(switches.iter().map(|(k, v)| (k, v)));
    super::session::hide_console(&mut cmd);
    let out = cmd
        .output()
        .map_err(|e| format!("{}: {e}", native::PACKER))?;
    let key = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if out.status.success() && key.starts_with("csr-pack ") {
        Ok(key)
    } else {
        Err(format!(
            "{} --key: {}",
            native::PACKER,
            said(&String::from_utf8_lossy(&out.stderr))
        ))
    }
}

fn starter_status(starter: &Path, game: &Path, folder: &Path) -> Result<PackStatus, String> {
    if !starter.is_file() {
        return Err(format!("{} is missing", native::STARTER));
    }
    let mut cmd = Command::new(starter);
    cmd.arg("status")
        .arg("--game")
        .arg(game)
        .arg("--native")
        .arg(folder)
        .current_dir(folder)
        .stdin(Stdio::null());
    clear_env(&mut cmd);
    super::session::hide_console(&mut cmd);
    let out = cmd.output().map_err(|e| e.to_string())?;
    let text = String::from_utf8_lossy(&out.stdout);
    match (out.status.code(), native::status_of(&text)) {
        (Some(0 | NOT_READY), Some(s)) => Ok(s),
        _ => Err(said(&String::from_utf8_lossy(&out.stderr))),
    }
}

/// The starter's own reason, without its name.
fn said(err: &str) -> String {
    let line = err
        .lines()
        .rev()
        .find(|l| !l.trim().is_empty())
        .unwrap_or("");
    line.trim()
        .strip_prefix(ERROR.trim_end())
        .unwrap_or(line)
        .trim()
        .to_string()
}

/// Only what the launcher says applies: inherited switches are cleared. The
/// card is the one the program takes (`HUSTLER_ADAPTER`), unset here.
fn clear_env(cmd: &mut Command) {
    for (key, _) in std::env::vars_os() {
        let name = key.to_string_lossy().to_ascii_uppercase();
        if native::CLEARED_PREFIXES.iter().any(|p| name.starts_with(p)) {
            cmd.env_remove(key);
        }
    }
}

/// How far a making is.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PackRun {
    /// `pack <done>/<total>` (the starter) or `<done> of <total>, <s> s`
    /// (csr-pack): the game's shader containers converted.
    pub done: u64,
    pub total: u64,
    /// The PC program is made (its line came, or its step ended).
    pub program: bool,
    /// The card line (`card <name>: programs for <kind>`), or csr-pack's card kind.
    pub card: Option<String>,
    /// Made by csr's own maker.
    pub ours: bool,
    /// csr-pack's `<n> not made`: programs the pack has none of (no stand-in
    /// for any; listed in `render.pack.missing.txt`).
    pub not_made: Option<u64>,
    /// Set once the making has ended: `Ok` with its summary, or its reason.
    pub finished: Option<Result<String, String>>,
}

impl PackRun {
    /// Fraction done in 0..=1, once the total is known.
    pub fn fraction(&self) -> Option<f32> {
        if matches!(self.finished, Some(Ok(_))) {
            return Some(1.0);
        }
        (self.total > 0).then(|| (self.done as f32 / self.total as f32).clamp(0.0, 1.0))
    }

    /// Folds one line of the maker's output in.
    pub fn feed(&mut self, line: &str) {
        let line = line.trim();
        if let Some((done, total)) =
            native::pack_progress_of(line).or_else(|| native::packer_progress_of(line))
        {
            self.done = done;
            self.total = total;
        } else if line.starts_with("program ") {
            self.program = true;
        } else if let Some(rest) = line.strip_prefix("card ") {
            self.card = Some(rest.to_string());
        } else if let Some(n) = line
            .strip_suffix(" not made")
            .and_then(|n| n.trim().parse().ok())
        {
            self.not_made = Some(n);
        }
    }
}

/// What a step of a making is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StepKind {
    /// The PC program (the starter's `prepare` makes both).
    Program,
    Pack,
}

/// One program a making runs.
#[derive(Clone, Debug)]
pub struct Step {
    pub program: PathBuf,
    pub args: Vec<OsString>,
    pub cwd: PathBuf,
    /// Set besides a cleared environment.
    pub env: Vec<(String, String)>,
    pub priority: Priority,
    pub kind: StepKind,
}

/// What is done once every step has ended well (csr-pack: the key checked
/// and the starter's note written).
pub type After = Box<dyn FnOnce() -> Result<(), String> + Send>;

/// A running making: the starter's `prepare`, or csr's own steps.
pub struct PackJob {
    pub started: Instant,
    child: Arc<Mutex<Option<Child>>>,
    stop: Arc<AtomicBool>,
    state: Arc<Mutex<PackRun>>,
}

/// What csr's own maker makes: for which card, from which game, into which folder.
#[derive(Clone, Debug)]
pub struct OurMaking {
    pub packer: PathBuf,
    /// The PC program's tool, when the program is to be made first.
    pub tool: Option<PathBuf>,
    /// The game's executable (for the PC program) and its folder (for the pack).
    pub exe: PathBuf,
    pub game: PathBuf,
    /// The program's folder.
    pub folder: PathBuf,
    /// csr-pack's card kind (`amd-64-rdna2`) and the starter's (`amd-64`).
    pub card: String,
    pub kind: String,
    /// The game build (BLAKE3 of its exe) for the starter's note.
    pub build: String,
    /// The key the pack must come out with.
    pub key: String,
    pub switches: Switches,
    pub threads: usize,
    pub priority: Priority,
}

impl OurMaking {
    /// The steps: the PC program first when it is missing, then the pack.
    pub fn steps(&self) -> Vec<Step> {
        let mut out = Vec::new();
        if let Some(tool) = &self.tool {
            out.push(Step {
                program: tool.clone(),
                args: vec![
                    "pc-program".into(),
                    self.exe.clone().into(),
                    self.folder.join(native::PROGRAMS[0]).into(),
                ],
                cwd: self.folder.clone(),
                env: Vec::new(),
                priority: self.priority,
                kind: StepKind::Program,
            });
        }
        out.push(Step {
            program: self.packer.clone(),
            args: vec![
                self.game.clone().into(),
                self.folder.join(native::PACK).into(),
                "--card".into(),
                self.card.clone().into(),
                "--threads".into(),
                self.threads.max(1).to_string().into(),
                "--missing".into(),
                self.folder.join(native::PACK_MISSING).into(),
            ],
            cwd: self.folder.clone(),
            env: self.switches.clone(),
            priority: self.priority,
            kind: StepKind::Pack,
        });
        out
    }

    /// After the steps: the pack's key must be the one asked for; then the
    /// starter's note says the game build, kind and size it is for.
    pub fn after(&self) -> After {
        let (folder, key, build, kind) = (
            self.folder.clone(),
            self.key.clone(),
            self.build.clone(),
            self.kind.clone(),
        );
        Box::new(move || finish_ours(&folder, &key, &build, &kind))
    }
}

/// Checks the pack csr-pack made in `folder` against `key` and writes the
/// starter's note for it.
pub fn finish_ours(folder: &Path, key: &str, build: &str, kind: &str) -> Result<(), String> {
    let made = std::fs::read_to_string(folder.join(native::PACK_KEY)).unwrap_or_default();
    if made.trim() != key.trim() {
        return Err(format!(
            "{} says another key than the one asked for",
            native::PACK_KEY
        ));
    }
    let bytes = std::fs::metadata(folder.join(native::PACK))
        .map_err(|e| format!("{}: {e}", native::PACK))?
        .len();
    if build.trim().is_empty() {
        return Err("the game build is not known".into());
    }
    std::fs::write(
        folder.join(native::PACK_NOTE),
        native::pack_note(build.trim(), kind, bytes),
    )
    .map_err(|e| format!("{}: {e}", native::PACK_NOTE))
}

impl PackJob {
    /// Starts making the PC program and the pack for the game in `game`,
    /// into `folder` (the program's), by the starter. Its output goes to
    /// `log` too.
    pub fn start(starter: &Path, game: &Path, folder: &Path, log: &Path) -> io::Result<Self> {
        let step = Step {
            program: starter.to_path_buf(),
            args: vec![
                "prepare".into(),
                "--game".into(),
                game.into(),
                "--native".into(),
                folder.into(),
            ],
            cwd: folder.to_path_buf(),
            env: Vec::new(),
            priority: Priority::Normal,
            kind: StepKind::Pack,
        };
        Self::run(vec![step], None, PackRun::default(), log)
    }

    /// Starts csr's own making.
    pub fn ours(making: &OurMaking, log: &Path) -> io::Result<Self> {
        let run = PackRun {
            card: Some(making.card.clone()),
            ours: true,
            program: making.tool.is_none(),
            ..Default::default()
        };
        Self::run(making.steps(), Some(making.after()), run, log)
    }

    /// Runs `steps` one after another (each's output to `log`), then `after`.
    pub fn run(
        steps: Vec<Step>,
        after: Option<After>,
        run: PackRun,
        log: &Path,
    ) -> io::Result<Self> {
        if let Some(dir) = log.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let file = Arc::new(Mutex::new(std::fs::File::create(log)?));
        let child: Arc<Mutex<Option<Child>>> = Arc::new(Mutex::new(None));
        let stop = Arc::new(AtomicBool::new(false));
        let state = Arc::new(Mutex::new(run));
        let (c, st, s) = (Arc::clone(&child), Arc::clone(&stop), Arc::clone(&state));
        thread::Builder::new()
            .name("csr-pack-run".into())
            .spawn(move || {
                let end = run_steps(&steps, after, &c, &st, &s, &file);
                if let Ok(mut s) = s.lock() {
                    s.finished = Some(end);
                }
            })?;
        Ok(Self {
            started: Instant::now(),
            child,
            stop,
            state,
        })
    }

    pub fn snapshot(&self) -> PackRun {
        self.state.lock().map(|s| s.clone()).unwrap_or_default()
    }

    /// Stops the making (what was made is kept for the next run).
    pub fn stop(&self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Ok(mut c) = self.child.lock()
            && let Some(c) = c.as_mut()
        {
            let _ = c.kill();
        }
    }
}

fn run_steps(
    steps: &[Step],
    after: Option<After>,
    child: &Mutex<Option<Child>>,
    stop: &AtomicBool,
    state: &Arc<Mutex<PackRun>>,
    file: &Arc<Mutex<std::fs::File>>,
) -> Result<String, String> {
    let stopped = || Err::<String, String>("stopped".into());
    for step in steps {
        if stop.load(Ordering::SeqCst) {
            return stopped();
        }
        let mut cmd = Command::new(&step.program);
        cmd.args(&step.args)
            .current_dir(&step.cwd)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        clear_env(&mut cmd);
        cmd.envs(step.env.iter().map(|(k, v)| (k, v)));
        super::session::with_priority(&mut cmd, step.priority);
        if let Ok(mut f) = file.lock() {
            use std::io::Write;
            let _ = writeln!(f, "> {} {:?}", step.program.display(), step.args);
        }
        let mut spawned = cmd
            .spawn()
            .map_err(|e| format!("{}: {e}", step.program.display()))?;
        let errors = Arc::new(Mutex::new(String::new()));
        let mut readers = Vec::new();
        if let Some(out) = spawned.stdout.take() {
            readers.push(reader(out, Arc::clone(state), Arc::clone(file), None));
        }
        if let Some(err) = spawned.stderr.take() {
            readers.push(reader(
                err,
                Arc::clone(state),
                Arc::clone(file),
                Some(Arc::clone(&errors)),
            ));
        }
        if let Ok(mut c) = child.lock() {
            *c = Some(spawned);
        }
        // A stop that came while it started.
        if stop.load(Ordering::SeqCst)
            && let Ok(mut c) = child.lock()
            && let Some(c) = c.as_mut()
        {
            let _ = c.kill();
        }
        for r in readers.into_iter().flatten() {
            let _ = r.join();
        }
        let code = child
            .lock()
            .ok()
            .and_then(|mut c| c.take())
            .and_then(|mut c| c.wait().ok())
            .and_then(|s| s.code());
        if stop.load(Ordering::SeqCst) {
            return stopped();
        }
        let reason = errors.lock().map(|e| said(&e)).unwrap_or_default();
        match code {
            Some(0) => {}
            Some(n) if reason.is_empty() => return Err(format!("exit {n}")),
            None if reason.is_empty() => return stopped(),
            _ => return Err(reason),
        }
        if step.kind == StepKind::Program
            && let Ok(mut s) = state.lock()
        {
            s.program = true;
        }
    }
    if let Some(after) = after {
        after()?;
    }
    Ok(String::new())
}

fn reader(
    from: impl Read + Send + 'static,
    state: Arc<Mutex<PackRun>>,
    file: Arc<Mutex<std::fs::File>>,
    errors: Option<Arc<Mutex<String>>>,
) -> io::Result<thread::JoinHandle<()>> {
    thread::Builder::new()
        .name("csr-pack-read".into())
        .spawn(move || {
            for line in BufReader::new(from).lines().map_while(Result::ok) {
                if let Ok(mut f) = file.lock() {
                    use std::io::Write;
                    let _ = writeln!(f, "{line}");
                }
                if let Some(e) = &errors
                    && let Ok(mut e) = e.lock()
                {
                    e.push_str(&line);
                    e.push('\n');
                }
                if let Ok(mut s) = state.lock() {
                    s.feed(&line);
                }
            }
        })
}

/// The log a making writes.
pub fn log_path(logs: &Path) -> PathBuf {
    logs.join("pack.log")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_makings_lines_are_read() {
        let mut r = PackRun::default();
        assert_eq!(r.fraction(), None);
        r.feed("card Some Card (1002:73df, 12272 MiB): programs for amd-64");
        r.feed("program made csr.exe");
        r.feed("pack 300/1200");
        assert_eq!((r.done, r.total, r.program), (300, 1200, true));
        assert_eq!(
            r.card.as_deref(),
            Some("Some Card (1002:73df, 12272 MiB): programs for amd-64")
        );
        assert!((r.fraction().unwrap() - 0.25).abs() < 1e-6);
        r.feed("pack 1500 programs and 20 halves of pairs made for amd-64, 3 not");
        assert_eq!(r.done, 300, "the summary line is not progress");
        r.finished = Some(Ok(String::new()));
        assert_eq!(r.fraction(), Some(1.0));
    }

    #[test]
    fn csr_packs_lines_are_read() {
        let mut r = PackRun::default();
        r.feed("4500 of 45000, 61 s");
        assert_eq!((r.done, r.total), (4500, 45000));
        r.feed("csr-pack 1 amd-64-rdna2 translator 0807a302ff0e5898 switches [] key 87607db76bad192a28746c1eda8f3850");
        r.feed("45000 containers in 2400 s: quad 1, vertex 2, pixel 3, compute 4, mesh 5 made, 6 joined, 7 kept from before (no replacements: every one is the game's own, translated)");
        assert_eq!((r.done, r.total), (4500, 45000), "not progress");
        r.feed("12 not made");
        assert_eq!(r.not_made, Some(12));
        r.feed("  12: the translator gave up: x");
        assert_eq!(r.not_made, Some(12));
    }

    #[test]
    fn our_making_runs_the_tool_then_the_packer() {
        let m = OurMaking {
            packer: PathBuf::from("bin\\csr-pack.exe"),
            tool: Some(PathBuf::from("bin\\csr-native.exe")),
            exe: PathBuf::from("game\\title.exe"),
            game: PathBuf::from("game"),
            folder: PathBuf::from("bin"),
            card: "amd-64-rdna2".into(),
            kind: "amd-64".into(),
            build: "ab".repeat(32),
            key: "csr-pack 1 amd-64-rdna2 translator x switches [] key y".into(),
            switches: vec![("LARP_FAST_FP".into(), "1".into())],
            threads: 10,
            priority: Priority::BelowNormal,
        };
        let steps = m.steps();
        assert_eq!(steps.len(), 2);
        assert_eq!(steps[0].kind, StepKind::Program);
        assert_eq!(steps[0].args[0], "pc-program");
        assert_eq!(
            steps[0].args[2],
            OsString::from(Path::new("bin").join("csr.exe"))
        );
        let a: Vec<String> = steps[1]
            .args
            .iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        assert_eq!(a[0], "game");
        assert_eq!(a[2..6], ["--card", "amd-64-rdna2", "--threads", "10"]);
        assert!(a[7].ends_with("render.pack.missing.txt"));
        assert_eq!(steps[1].env, m.switches);
        let only = OurMaking { tool: None, ..m };
        assert_eq!(only.steps().len(), 1);
    }

    #[test]
    fn our_pack_is_checked_by_its_key_and_gets_the_starters_note() {
        let dir = crate::fsutil::test_dir("starter-ours");
        let build = "ab".repeat(32);
        let key = "csr-pack 1 amd-64-rdna2 translator x switches [] key 0123";
        std::fs::write(dir.join("render.pack"), b"HUSTLER2-twelve").unwrap();
        std::fs::write(
            dir.join("render.pack.key"),
            "csr-pack 1 nvidia-32 translator x switches [] key 9",
        )
        .unwrap();
        assert!(
            finish_ours(&dir, key, &build, "amd-64").is_err(),
            "another key"
        );
        assert!(!dir.join("render.pack.from").exists());
        std::fs::write(dir.join("render.pack.key"), key).unwrap();
        finish_ours(&dir, key, &build, "amd-64").unwrap();
        assert_eq!(
            std::fs::read_to_string(dir.join("render.pack.from")).unwrap(),
            format!("{build} amd-64 4 15")
        );
    }

    #[test]
    fn the_starters_reason_is_its_last_line() {
        assert_eq!(
            said("csr-starter: --game <the game's folder> is needed\n"),
            "--game <the game's folder> is needed"
        );
        assert_eq!(said("x\nsomething else\n\n"), "something else");
        assert!(
            status(
                Path::new("no-such-starter.exe"),
                Path::new("g"),
                Path::new("n")
            )
            .is_err()
        );
    }
}
