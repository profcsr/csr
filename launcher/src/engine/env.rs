//! Turns settings into the program's environment.
//!
//! Rules:
//! - The base (the declared console preset, see [`super::native`]) is
//!   always set. The integrity gates need nothing: they are the program's
//!   defaults.
//! - An option that is off is *unset*, never `0`: the program's default
//!   and its shader-cache identity stay as they are.
//! - Picture settings are not variables: they live in `settings.ini`, which
//!   the in-game menu can change while playing (a variable would win over it).

use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use crate::config::Settings;
use crate::config::options;
use crate::paths::Layout;
use crate::system::CpuTier;

/// What "Measure performance" sets (runtime only).
pub const MEASURE: &[(&str, &str)] = &[("LARP_FG_SKIP_REASONS", "1")];

/// What the program is started for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Play,
    /// Play once with every gate-relaxing and experimental option off.
    SafePlay,
    /// The compile-only run: every pipeline, then exit.
    PrepareShaders,
    /// The program's own fair benchmark (asked for through its menu file).
    Benchmark,
}

/// Everything needed to start the program.
#[derive(Clone, Debug)]
pub struct LaunchPlan {
    pub program: PathBuf,
    pub env: Vec<(String, String)>,
    pub cwd: PathBuf,
    pub log: PathBuf,
    /// Where the program's own console output goes (it writes its log
    /// itself, `HUSTLER_LOG_FILE`): a file of its own beside the log.
    pub console: PathBuf,
    /// The build tier of the library, when a tier build is copied in.
    pub tier: Option<CpuTier>,
    /// The tier build copied to `install_to` before the start, if any.
    pub source: Option<PathBuf>,
    /// Where `source` is copied to: the program's library.
    pub install_to: Option<PathBuf>,
    /// The process's priority (high only for a compile-only run the player
    /// asked to have every core for).
    pub priority: super::session::Priority,
}

/// Why the program cannot be started; each has a friendly message.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PlanError {
    NoGameFolder,
    GameExeMissing,
    /// The program (`bin\\csr.exe`) is not there.
    NativeMissing,
    /// The program's translated programs (`bin\\render.pack`) are not
    /// beside it.
    PackMissing,
    /// The launcher runs as administrator: an elevated game gets its own,
    /// empty GPU shader cache.
    Elevated,
    /// DLLs that are no part of csr lie beside the program (proxies a mod
    /// or a tool leaves there): Windows would load them into the game
    /// ([`strays`]). Their names.
    StrayDll(Vec<String>),
}

impl PlanError {
    pub const ALL: [PlanError; 6] = [
        PlanError::NoGameFolder,
        PlanError::GameExeMissing,
        PlanError::NativeMissing,
        PlanError::PackMissing,
        PlanError::Elevated,
        PlanError::StrayDll(Vec::new()),
    ];
    pub fn message_key(&self) -> &'static str {
        match self {
            Self::NoGameFolder => "err.no_game_folder",
            Self::GameExeMissing => "err.game_exe_missing",
            Self::NativeMissing => "err.native_missing",
            Self::PackMissing => "err.pack_missing",
            Self::Elevated => "err.elevated",
            Self::StrayDll(_) => "err.stray_dll",
        }
    }

    /// What the player is told, with the files' names where there are any.
    pub fn message(&self) -> String {
        match self {
            Self::StrayDll(files) => {
                crate::i18n::trf(self.message_key(), &[("files", &files.join(", "))])
            }
            _ => crate::i18n::tr(self.message_key()).to_owned(),
        }
    }
}

/// The DLL names Windows takes from a program's own folder before its own
/// (those mods, overlays and tools put there as proxies): none is csr's.
const PROXIES: &[&str] = &[
    "d3d9.dll",
    "d3d10.dll",
    "d3d11.dll",
    "d3d12.dll",
    "dxgi.dll",
    "dinput8.dll",
    "dsound.dll",
    "opengl32.dll",
    "version.dll",
    "winmm.dll",
    "winhttp.dll",
    "wininet.dll",
    "xinput1_3.dll",
    "xinput1_4.dll",
    "xinput9_1_0.dll",
    "ReShade32.dll",
    "ReShade64.dll",
];

/// The player's own ReShade, allowed beside the program while the option
/// "reshade" is on (the program loads it then, `LARP_RESHADE`).
pub const RESHADE: &str = "ReShade64.dll";

/// The files in `folder` (the program's) that Windows would load into the
/// game and that are not csr's: proxy DLLs ([`PROXIES`]) and `.asi`
/// plugins; with `reshade`, [`RESHADE`] is not one of them, and a
/// `dxgi.dll` that is the player's own OptiScaler ([`is_optiscaler_copy`])
/// never is (a start with the option off takes it away first,
/// [`arrange_optiscaler`]). Sorted.
pub fn strays(folder: &Path, reshade: bool) -> Vec<String> {
    let Ok(dir) = std::fs::read_dir(folder) else {
        return Vec::new();
    };
    let mut out: Vec<String> = dir
        .flatten()
        .filter(|e| e.path().is_file())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|name| {
            let proxy = PROXIES.iter().any(|p| p.eq_ignore_ascii_case(name))
                || name.to_ascii_lowercase().ends_with(".asi");
            proxy
                && !(reshade && name.eq_ignore_ascii_case(RESHADE))
                && !(name.eq_ignore_ascii_case(OPTISCALER_PROXY) && is_optiscaler_copy(folder))
        })
        .collect();
    out.sort();
    out
}

/// The player's own OptiScaler: its `dxgi.dll` in this folder beside the
/// program (`bin\optiscaler\dxgi.dll`), as the native program's F10 row
/// `optiscaler` (`LARP_OPTISCALER`, csr-pc `system::optiscaler`) reads it.
pub const OPTISCALER_DIR: &str = "optiscaler";
/// The proxy's name, in its folder and beside the program.
pub const OPTISCALER_PROXY: &str = "dxgi.dll";
/// How the start check names an OptiScaler copy it lets through.
pub const OPTISCALER_NOTE: &str = "OptiScaler (your own, chosen in F10)";

/// `folder\dxgi.dll` is byte for byte (SHA-256) the player's own
/// `folder\optiscaler\dxgi.dll`. The answer is kept while both files keep
/// their size and time (the Play state asks every frame).
pub fn is_optiscaler_copy(folder: &Path) -> bool {
    use std::sync::Mutex;
    type Seen = Option<(Vec<u8>, bool)>;
    static SEEN: Mutex<Seen> = Mutex::new(None);
    let placed = folder.join(OPTISCALER_PROXY);
    let source = folder.join(OPTISCALER_DIR).join(OPTISCALER_PROXY);
    // Each file's size and time to the nanosecond.
    let mut id = placed.as_os_str().as_encoded_bytes().to_vec();
    for f in [&placed, &source] {
        if let Ok(m) = std::fs::metadata(f) {
            id.extend(m.len().to_le_bytes());
            if let Ok(d) = m
                .modified()
                .map(|t| t.duration_since(std::time::UNIX_EPOCH))
            {
                id.extend(d.unwrap_or_default().as_nanos().to_le_bytes());
            }
        }
        id.push(0xFF);
    }
    let mut seen = SEEN.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((was, same)) = seen.as_ref()
        && *was == id
    {
        return *same;
    }
    let same = source.is_file() && same_file_bytes(&placed, &source).unwrap_or(false);
    *seen = Some((id, same));
    same
}

/// What a start did with OptiScaler's copy beside the program.
#[derive(Debug, PartialEq, Eq)]
pub enum OptiStep {
    /// Nothing to do.
    Nothing,
    /// On, and the copy is there.
    Kept,
    /// On: the player's file copied beside the program for this start.
    Put,
    /// Off: the copy (only a file identical to the player's) taken away.
    TakenAway,
    /// On, and there is no `optiscaler\dxgi.dll`.
    NoSource,
    /// Another `dxgi.dll` is beside the program: left as it is (the start
    /// check names it).
    NotOurs,
    /// A file could not be copied or removed.
    Failed(String),
}

impl OptiStep {
    /// The launch log's line for it (`None`: nothing to say).
    pub fn line(&self) -> Option<String> {
        let dir = format!("{OPTISCALER_DIR}\\{OPTISCALER_PROXY}");
        Some(match self {
            OptiStep::Nothing => return None,
            OptiStep::Kept => {
                format!("{OPTISCALER_NOTE}: {OPTISCALER_PROXY} beside the program is {dir}")
            }
            OptiStep::Put => format!("{OPTISCALER_NOTE}: {dir} copied beside the program"),
            OptiStep::TakenAway => {
                format!("OptiScaler off: its copy beside the program taken away")
            }
            OptiStep::NoSource => format!("{OPTISCALER_NOTE}: chosen, but there is no {dir}"),
            OptiStep::NotOurs => format!(
                "OptiScaler: the {OPTISCALER_PROXY} beside the program is not {dir}: left as it is"
            ),
            OptiStep::Failed(e) => format!("OptiScaler: {e}"),
        })
    }
}

/// Before a start, the files beside the program (`folder`) as the option
/// `optiscaler` (the F10 row) asks, by the native program's own rule: on, the
/// player's `optiscaler\dxgi.dll` is copied beside the program when no
/// `dxgi.dll` is there (so this start has it, not only the next); off, a
/// `dxgi.dll` identical to it is taken away. Another `dxgi.dll` is never
/// touched, and the player's own file in its folder never is.
pub fn arrange_optiscaler(folder: &Path, on: bool) -> OptiStep {
    let placed = folder.join(OPTISCALER_PROXY);
    let source = folder.join(OPTISCALER_DIR).join(OPTISCALER_PROXY);
    let ours = placed.is_file() && is_optiscaler_copy(folder);
    match (on, source.is_file(), placed.exists()) {
        (true, false, _) => OptiStep::NoSource,
        (true, true, false) => match std::fs::copy(&source, &placed) {
            Ok(_) => OptiStep::Put,
            Err(e) => OptiStep::Failed(format!("{} not copied: {e}", source.display())),
        },
        (true, true, true) if ours => OptiStep::Kept,
        (true, true, true) => OptiStep::NotOurs,
        (false, _, true) if ours => match std::fs::remove_file(&placed) {
            Ok(()) => OptiStep::TakenAway,
            Err(e) => OptiStep::Failed(format!("the copy beside the program stays: {e}")),
        },
        (false, ..) => OptiStep::Nothing,
    }
}

/// What the plan needs to know about this PC.
#[derive(Clone, Copy, Debug, Default)]
pub struct Pc {
    pub cpu: CpuTier,
    pub elevated: bool,
}

/// Copies the tier build `source` to `target` unless it is already there
/// (same size and bytes). Written beside it first and then moved over, so a
/// failed copy never leaves half a file. The copy keeps the source's
/// modification time (Windows' CopyFile does).
pub fn install_engine(source: &Path, target: &Path) -> std::io::Result<bool> {
    if same_file_bytes(source, target)? {
        return Ok(false);
    }
    let mut tmp = target.as_os_str().to_owned();
    tmp.push(".new");
    let tmp = PathBuf::from(tmp);
    std::fs::copy(source, &tmp)?;
    if let Err(e) = std::fs::rename(&tmp, target) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    Ok(true)
}

fn same_file_bytes(a: &Path, b: &Path) -> std::io::Result<bool> {
    let (ma, mb) = match (std::fs::metadata(a), std::fs::metadata(b)) {
        (Ok(x), Ok(y)) => (x, y),
        (Err(e), _) => return Err(e),
        (_, Err(_)) => return Ok(false),
    };
    if ma.len() != mb.len() {
        return Ok(false);
    }
    let hash = |p: &Path| -> std::io::Result<Vec<u8>> {
        use std::io::Read;
        let mut h = Sha256::new();
        let mut f = std::fs::File::open(p)?;
        let mut buf = vec![0u8; 1 << 20];
        loop {
            let n = f.read(&mut buf)?;
            if n == 0 {
                break;
            }
            h.update(&buf[..n]);
        }
        Ok(h.finalize().to_vec())
    };
    Ok(hash(a)? == hash(b)?)
}

/// The options whose variables a start in `mode` sets.
pub fn active_options(settings: &Settings, mode: Mode) -> Vec<(&'static str, &'static str)> {
    let mut out = Vec::new();
    for o in options::OPTIONS {
        if !settings.is_on(o.id) {
            continue;
        }
        if mode == Mode::SafePlay && o.tier.is_risky() {
            continue;
        }
        out.extend(settings.option_vars(o));
    }
    out
}

/// The log a start in `mode` writes: the compile-only run's is named as the
/// build's own scripts name it ([`super::native::PREPARE_LOG`]).
pub fn log_path(layout: &Layout, mode: Mode) -> PathBuf {
    let name = match mode {
        Mode::PrepareShaders => super::native::PREPARE_LOG,
        Mode::Benchmark => "benchmark.log",
        Mode::Play | Mode::SafePlay => "play.log",
    };
    layout.logs().join(name)
}

/// The program's environment for these settings (see [`super::native`]),
/// sorted by name.
pub fn env_vars(
    settings: &Settings,
    layout: &Layout,
    mode: Mode,
    program: &Path,
) -> Vec<(String, String)> {
    let prepare = mode == Mode::PrepareShaders;
    let mut env = super::native::base_vars(
        settings,
        layout,
        program,
        &log_path(layout, mode),
        prepare,
        mode == Mode::SafePlay,
    );
    for (k, v) in active_options(settings, mode) {
        env.push((k.to_string(), v.to_string()));
    }
    // Every frame's present interval (runtime only). A program without the
    // switch leaves its 5-second figures.
    if matches!(mode, Mode::Play | Mode::SafePlay) {
        env.push((
            super::native::FRAME_TIMES.to_string(),
            layout.logs().join("frametimes.txt").display().to_string(),
        ));
    }
    if settings.measure && !prepare {
        for &(k, v) in MEASURE {
            env.push((k.to_string(), v.to_string()));
        }
    }
    env.sort();
    env.dedup_by(|a, b| a.0 == b.0);
    env
}

/// What decides the shader cache's identity, in readable parts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyParts {
    /// The program's files (size and time), as bytes.
    pub engine: Vec<u8>,
    /// Every cache-keyed variable a start sets (`NAME=value`), sorted.
    pub items: Vec<String>,
}

fn file_bytes(file: &Path, bytes: &mut Vec<u8>) {
    if let Ok(m) = std::fs::metadata(file) {
        bytes.extend(m.len().to_le_bytes());
        if let Ok(t) = m.modified()
            && let Ok(d) = t.duration_since(std::time::UNIX_EPOCH)
        {
            bytes.extend(d.as_secs().to_le_bytes());
        }
    }
}

/// The program, its library and its pack, and the shader-keyed options.
/// (The driver is added by the caller, who knows it: [`with_driver`].) No
/// profile field or menu row is part of it: the screen effects (vignette,
/// aim vignette, heat haze) are the engine's own way past each effect, or a
/// patch of its code at the start, never a change of what is translated.
pub fn key_parts(settings: &Settings, program: &Path, cpu: CpuTier) -> KeyParts {
    let mut bytes = Vec::new();
    for f in super::native::identity_files(program, cpu) {
        file_bytes(&f, &mut bytes);
    }
    // (`renderer=native` is in every prepared key: kept so they stay valid.)
    let mut keyed: Vec<String> = vec!["renderer=native".to_string()];
    for o in options::OPTIONS.iter().filter(|o| o.keyed) {
        for (k, v) in settings.option_vars(o) {
            keyed.push(format!("{k}={v}"));
        }
    }
    keyed.sort();
    KeyParts {
        engine: bytes,
        items: keyed,
    }
}

/// A hash of what decides the shader cache's identity. When it differs from
/// the last finished compile-only run, the next start compiles first.
pub fn shader_key(settings: &Settings, program: &Path, cpu: CpuTier) -> String {
    hash_parts(&key_parts(settings, program, cpu))
}

/// The program keeps compiled pipelines per driver too: a new driver means
/// compiling again, which the launcher does before play (never the
/// program's own window that offers to play before it is done).
pub fn with_driver(mut parts: KeyParts, driver: Option<&str>) -> KeyParts {
    if let Some(d) = driver
        .map(str::trim)
        .filter(|d| !d.is_empty() && !d.contains('|'))
    {
        parts.items.push(format!("driver={d}"));
        parts.items.sort();
    }
    parts
}

/// The identity's hash, as kept in `csr.ini`.
pub fn hash_parts(parts: &KeyParts) -> String {
    let mut h = Sha256::new();
    h.update(&parts.engine);
    for k in &parts.items {
        h.update(k.as_bytes());
        h.update([0]);
    }
    h.finalize()
        .iter()
        .take(12)
        .map(|b| format!("{b:02x}"))
        .collect()
}

impl KeyParts {
    /// One line for `csr.ini`: the program's bytes in hex, then the items.
    pub fn encode(&self) -> String {
        let hex: String = self.engine.iter().map(|b| format!("{b:02x}")).collect();
        let mut out = format!("e:{hex}");
        for i in &self.items {
            out.push('|');
            out.push_str(i);
        }
        out
    }

    pub fn decode(text: &str) -> Option<KeyParts> {
        let mut it = text.split('|');
        let hex = it.next()?.strip_prefix("e:")?;
        if hex.len() % 2 != 0 || !hex.is_ascii() {
            return None;
        }
        let engine = (0..hex.len() / 2)
            .map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).ok())
            .collect::<Option<Vec<u8>>>()?;
        Some(KeyParts {
            engine,
            items: it.map(str::to_string).collect(),
        })
    }
}

/// Why the shaders must be prepared again.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Why {
    /// Never prepared.
    First,
    Engine,
    /// A new graphics driver.
    Driver,
    /// A shader-affecting option (its id) was turned on, off or changed.
    Option(&'static str),
    /// Something that affects shaders changed (no record of what).
    Other,
}

/// The reasons the current parts differ from the prepared ones (`prepared`
/// is the stored line; `key_known` tells whether a prepared key exists).
pub fn why_changed(prepared: &str, key_known: bool, now: &KeyParts) -> Vec<Why> {
    if !key_known {
        return vec![Why::First];
    }
    let Some(old) = KeyParts::decode(prepared) else {
        return vec![Why::Other];
    };
    let mut out = Vec::new();
    if old.engine != now.engine {
        out.push(Why::Engine);
    }
    let var_of = |i: &str| i.split('=').next().unwrap_or("").to_string();
    let mut names: Vec<String> = Vec::new();
    for i in old.items.iter().chain(now.items.iter()) {
        if old.items.contains(i) && now.items.contains(i) {
            continue;
        }
        let v = var_of(i);
        if !names.contains(&v) {
            names.push(v);
        }
    }
    let mut driver = false;
    let mut opts: Vec<&'static str> = Vec::new();
    let mut other = false;
    for v in &names {
        if v == "driver" {
            driver = true;
        } else if let Some(o) = options::OPTIONS
            .iter()
            .find(|o| o.keyed && o.vars.iter().any(|(k, _)| k == v))
        {
            if !opts.contains(&o.id) {
                opts.push(o.id);
            }
        } else {
            other = true;
        }
    }
    if driver {
        out.push(Why::Driver);
    }
    out.extend(opts.into_iter().map(Why::Option));
    if other || out.is_empty() {
        out.push(Why::Other);
    }
    out
}

/// Checks the folders and builds the full launch plan.
pub fn plan(
    settings: &Settings,
    layout: &Layout,
    mode: Mode,
    pc: Pc,
) -> Result<LaunchPlan, PlanError> {
    if pc.elevated {
        return Err(PlanError::Elevated);
    }
    if settings.game_dir.trim().is_empty() && settings.game_exe.trim().is_empty() {
        return Err(PlanError::NoGameFolder);
    }
    if !settings.game_ready() {
        return Err(PlanError::GameExeMissing);
    }
    let program = super::native::program(settings, layout);
    if !program.is_file() {
        return Err(PlanError::NativeMissing);
    }
    if !super::native::pack(&program).is_file() {
        return Err(PlanError::PackMissing);
    }
    let log = log_path(layout, mode);
    // Its own folder is where it runs (as its start scripts do).
    let cwd = program
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| layout.bin());
    let found = strays(&cwd, settings.is_on("reshade"));
    if !found.is_empty() {
        return Err(PlanError::StrayDll(found));
    }
    // A CPU tier build of the library is copied beside the program first.
    let tier = super::native::tier_library(&program, pc.cpu);
    Ok(LaunchPlan {
        env: env_vars(settings, layout, mode, &program),
        install_to: tier
            .as_ref()
            .map(|_| super::native::library_target(&program)),
        program,
        cwd,
        console: log.with_extension("console.txt"),
        log,
        priority: super::session::Priority::Normal,
        tier: tier.as_ref().map(|t| t.1),
        source: tier.map(|t| t.0),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Console;
    use crate::fsutil::test_dir;

    fn get<'a>(env: &'a [(String, String)], k: &str) -> Option<&'a str> {
        env.iter().find(|(n, _)| n == k).map(|(_, v)| v.as_str())
    }

    #[test]
    fn proxies_beside_the_program_are_strays_and_reshade_only_while_asked() {
        let dir = test_dir("env-strays");
        for name in [
            "csr_native.dll",
            "DXGI.dll",
            "winmm.dll",
            "ReShade64.dll",
            "loader.asi",
            "nvngx_dlss.dll",
        ] {
            std::fs::write(dir.join(name), b"x").unwrap();
        }
        std::fs::create_dir_all(dir.join("d3d12.dll")).unwrap();
        assert_eq!(
            strays(&dir, false),
            ["DXGI.dll", "ReShade64.dll", "loader.asi", "winmm.dll"]
        );
        assert_eq!(strays(&dir, true), ["DXGI.dll", "loader.asi", "winmm.dll"]);
        assert!(strays(&dir.join("none"), false).is_empty());
        let e = PlanError::StrayDll(vec!["a.dll".into(), "b.dll".into()]);
        assert!(e.message().contains("a.dll, b.dll"));
    }

    #[test]
    fn a_stray_dxgi_blocks_and_only_the_own_optiscaler_copy_or_reshade_passes() {
        let (layout, mut s) = native_folder("env-optiscaler");
        let pc = Pc {
            cpu: CpuTier::Avx2,
            elevated: false,
        };
        let bin = layout.bin();
        std::fs::create_dir_all(bin.join(OPTISCALER_DIR)).unwrap();
        std::fs::write(bin.join("csr.exe"), b"x").unwrap();
        std::fs::write(bin.join("render.pack"), b"x").unwrap();
        assert!(plan(&s, &layout, Mode::Play, pc).is_ok());
        // A dxgi.dll that is not the player's OptiScaler blocks every start.
        std::fs::write(bin.join("dxgi.dll"), b"another proxy").unwrap();
        assert_eq!(
            plan(&s, &layout, Mode::Play, pc).unwrap_err(),
            PlanError::StrayDll(vec!["dxgi.dll".into()])
        );
        std::fs::write(bin.join(OPTISCALER_DIR).join("dxgi.dll"), b"optiscaler").unwrap();
        assert!(!is_optiscaler_copy(&bin));
        assert_eq!(arrange_optiscaler(&bin, true), OptiStep::NotOurs);
        assert_eq!(arrange_optiscaler(&bin, false), OptiStep::Nothing);
        assert_eq!(
            std::fs::read(bin.join("dxgi.dll")).unwrap(),
            b"another proxy"
        );
        // The option on: the player's file goes beside the program, and passes.
        std::fs::remove_file(bin.join("dxgi.dll")).unwrap();
        s.set_option("optiscaler", true);
        assert_eq!(arrange_optiscaler(&bin, true), OptiStep::Put);
        assert!(is_optiscaler_copy(&bin));
        assert!(plan(&s, &layout, Mode::Play, pc).is_ok());
        assert_eq!(arrange_optiscaler(&bin, true), OptiStep::Kept);
        assert!(OptiStep::Kept.line().unwrap().contains(OPTISCALER_NOTE));
        // Off: only that copy is taken away; the player's own file stays.
        assert_eq!(arrange_optiscaler(&bin, false), OptiStep::TakenAway);
        assert!(!bin.join("dxgi.dll").exists());
        assert!(bin.join(OPTISCALER_DIR).join("dxgi.dll").is_file());
        assert_eq!(arrange_optiscaler(&bin, false), OptiStep::Nothing);
        std::fs::remove_file(bin.join(OPTISCALER_DIR).join("dxgi.dll")).unwrap();
        assert_eq!(arrange_optiscaler(&bin, true), OptiStep::NoSource);
        // ReShade64.dll passes only with "Your own ReShade" on.
        std::fs::write(bin.join("ReShade64.dll"), b"reshade").unwrap();
        assert_eq!(
            plan(&s, &layout, Mode::Play, pc).unwrap_err(),
            PlanError::StrayDll(vec!["ReShade64.dll".into()])
        );
        s.set_option("reshade", true);
        assert!(plan(&s, &layout, Mode::Play, pc).is_ok());
    }

    #[test]
    fn plan_checks_the_folders_and_never_starts_elevated() {
        let dir = test_dir("env-plan");
        let layout = Layout::at(&dir);
        let pc = Pc {
            cpu: CpuTier::Avx2,
            elevated: false,
        };
        let mut s = Settings::default();
        assert_eq!(
            plan(&s, &layout, Mode::Play, pc).unwrap_err(),
            PlanError::NoGameFolder
        );
        let game = dir.join("game");
        std::fs::create_dir_all(&game).unwrap();
        s.game_dir = game.display().to_string();
        assert_eq!(
            plan(&s, &layout, Mode::Play, pc).unwrap_err(),
            PlanError::GameExeMissing
        );
        let admin = Pc {
            elevated: true,
            ..pc
        };
        assert_eq!(
            plan(&s, &layout, Mode::Play, admin).unwrap_err(),
            PlanError::Elevated
        );
    }

    #[test]
    fn a_tier_build_is_copied_once() {
        let dir = test_dir("env-install");
        std::fs::create_dir_all(&dir).unwrap();
        let (src, dst) = (dir.join("a.dll"), dir.join("b.dll"));
        std::fs::write(&src, b"avx2").unwrap();
        assert!(install_engine(&src, &dst).unwrap());
        assert_eq!(std::fs::read(&dst).unwrap(), b"avx2");
        assert!(!install_engine(&src, &dst).unwrap(), "already there");
    }

    #[test]
    fn shader_key_and_why_follow_keyed_options_only() {
        let program = Path::new("root").join("bin").join("csr.exe");
        let cpu = CpuTier::Avx2;
        let mut s = Settings::default();
        let prepared = key_parts(&s, &program, cpu);
        assert_eq!(prepared.items, ["renderer=native"]);
        let line = prepared.encode();
        assert_eq!(KeyParts::decode(&line), Some(prepared.clone()));
        assert_eq!(why_changed("", false, &prepared), vec![Why::First]);
        assert_eq!(why_changed(&line, true, &prepared), vec![Why::Other]);
        // Runtime only.
        s.set_option("anisotropy16", true);
        assert_eq!(key_parts(&s, &program, cpu), prepared);
        // Keyed, both ways.
        s.set_option("thread_layout", true);
        let on = key_parts(&s, &program, cpu);
        assert_eq!(
            why_changed(&line, true, &on),
            vec![Why::Option("thread_layout")]
        );
        assert_eq!(
            why_changed(&on.encode(), true, &prepared),
            vec![Why::Option("thread_layout")]
        );
        // A safe start drops only gate-relaxing and experimental options.
        assert_eq!(
            shader_key(&s.without_risky(), &program, cpu),
            hash_parts(&on)
        );
        let mut other = prepared.clone();
        other.engine.push(1);
        assert_eq!(why_changed(&line, true, &other), vec![Why::Engine]);
        assert_eq!(why_changed("", true, &prepared), vec![Why::Other]);
    }

    /// A launcher folder with a native program, its library and its pack, and
    /// a made-up game folder.
    fn native_folder(name: &str) -> (Layout, Settings) {
        let dir = test_dir(name);
        let layout = Layout::at(&dir);
        let game = dir.join("game");
        std::fs::create_dir_all(&game).unwrap();
        std::fs::write(
            game.join(crate::title::MANIFEST),
            "<Game><TitleId>1A2B3C4D</TitleId><ExecutableList>\
             <Executable Name=\"example_title.exe\" Id=\"Game\"/></ExecutableList></Game>",
        )
        .unwrap();
        std::fs::write(game.join("example_title.exe"), b"").unwrap();
        let s = Settings {
            game_dir: game.display().to_string(),
            ..Default::default()
        };
        (layout, s)
    }

    #[test]
    fn the_native_program_starts_with_the_preset_and_nothing_never_on() {
        let (layout, mut s) = native_folder("env-native");
        let pc = Pc {
            cpu: CpuTier::Avx2,
            elevated: false,
        };
        assert_eq!(
            plan(&s, &layout, Mode::Play, pc).unwrap_err(),
            PlanError::NativeMissing
        );
        std::fs::create_dir_all(layout.bin()).unwrap();
        std::fs::write(layout.bin().join("csr.exe"), b"x").unwrap();
        assert_eq!(
            plan(&s, &layout, Mode::Play, pc).unwrap_err(),
            PlanError::PackMissing
        );
        std::fs::write(layout.bin().join("render.pack"), b"x").unwrap();
        let p = plan(&s, &layout, Mode::Play, pc).unwrap();
        assert_eq!(p.program, layout.bin().join("csr.exe"));
        assert_eq!(p.cwd, layout.bin());
        assert_eq!(p.log, layout.logs().join("play.log"));
        assert_eq!(p.console, layout.logs().join("play.console.txt"));
        let e = &p.env;
        assert_eq!(get(e, "HUSTLER_LOG_FILE"), Some(p.log.to_str().unwrap()));
        assert_eq!(get(e, "HUSTLER_CONSOLE"), Some("series-s"));
        assert_eq!(get(e, "HUSTLER_PROFILE"), Some("main"));
        // The intro is a row of the program's menu: written into its file, never fixed here.
        assert_eq!(get(e, "HUSTLER_SKIP_INTRO"), None);
        assert_eq!(get(e, "HUSTLER_DISPLAY_MODE"), None);
        assert_eq!(get(e, "HUSTLER_D3D12_DRED"), Some("1"));
        assert_eq!(get(e, "LARP_NO_PLAY_NOW"), Some("1"));
        assert_eq!(
            get(e, "HUSTLER_PC_RENDER_PACK"),
            Some(layout.bin().join("render.pack").to_str().unwrap())
        );
        assert_eq!(
            get(e, "HUSTLER_DATA_DIR"),
            Some(layout.data().to_str().unwrap())
        );
        // G6: the preset alone. No frame generation, upscaler, resolution or frame cap; no
        // larp-only switch; no compile-only mode while playing.
        for k in [
            "HUSTLER_FRAME_GENERATION",
            "HUSTLER_UPSCALER",
            "HUSTLER_RESOLUTION",
            "HUSTLER_FRAME_RATE",
            "LARP_MODS",
            "LARP_SHADER_REPLACE",
            "LARP_DEFER_LISTS",
            "HUSTLER_PC_RENDER_COMPILE",
            "HUSTLER_PC_RENDER_PREPARE",
        ] {
            assert_eq!(get(e, k), None, "{k}");
        }
        // The frame-time file (the program writes it once it has the switch; the start moves
        // the last one aside).
        assert_eq!(
            get(e, "LARP_FRAME_TIMES"),
            Some(layout.logs().join("frametimes.txt").to_str().unwrap())
        );
        // No CPU tier builds of the library: nothing is copied.
        assert!(p.source.is_none() && p.install_to.is_none() && p.tier.is_none());
        assert_eq!(get(e, "LARP_SPIN_FIX"), None);
        s.set_option("anisotropy16", true);
        let e = plan(&s, &layout, Mode::Play, pc).unwrap().env;
        // (Its 16x is the menu row `aniso`, `native::OPTION_ROWS`: no variable fixes it.)
        assert_eq!(get(&e, "HUSTLER_ANISO"), None);
        assert_eq!(get(&e, "HUSTLER_ANISO_ALL"), Some("1"));
        assert_eq!(get(&e, "LARP_ANISOTROPY"), None);
        // The compile-only mode, with the same switches otherwise.
        let prep = plan(&s, &layout, Mode::PrepareShaders, pc).unwrap();
        assert_eq!(get(&prep.env, "HUSTLER_PC_RENDER_COMPILE"), Some("1"));
        // Named as the build's scripts name it, and the program is told so; play never
        // starts with pipelines missing (the compile window offers no "Play now").
        assert_eq!(prep.log, layout.logs().join("csr-prepare.log"));
        assert_eq!(
            get(&prep.env, "HUSTLER_LOG_FILE"),
            Some(prep.log.display().to_string().as_str())
        );
        assert_eq!(get(&prep.env, "LARP_NO_PLAY_NOW"), Some("1"));
        assert_eq!(get(&e, "LARP_NO_PLAY_NOW"), Some("1"));
        assert_eq!(prep.priority, crate::engine::session::Priority::Normal);
        assert_eq!(
            get(&prep.env, "LARP_FRAME_TIMES"),
            None,
            "no frames while compiling"
        );
        // A CPU tier build of the library is copied beside the program before the start.
        let avx2 = layout.bin().join("cpu").join("avx2");
        std::fs::create_dir_all(&avx2).unwrap();
        std::fs::write(avx2.join("csr_native.dll"), b"v3").unwrap();
        let tiered = plan(&s, &layout, Mode::Play, pc).unwrap();
        assert_eq!(tiered.source, Some(avx2.join("csr_native.dll")));
        assert_eq!(tiered.install_to, Some(layout.bin().join("csr_native.dll")));
        assert_eq!(tiered.tier, Some(CpuTier::Avx2));
        let base = Pc {
            cpu: CpuTier::Baseline,
            ..pc
        };
        assert!(
            plan(&s, &layout, Mode::Play, base)
                .unwrap()
                .source
                .is_none(),
            "not for this processor"
        );
        std::fs::remove_dir_all(layout.bin().join("cpu")).unwrap();
        let strip = |v: &[(String, String)]| -> Vec<(String, String)> {
            v.iter()
                .filter(|(k, _)| {
                    ![
                        "HUSTLER_PC_RENDER_COMPILE",
                        "HUSTLER_LOG_FILE",
                        "LARP_FRAME_TIMES",
                    ]
                    .contains(&k.as_str())
                })
                .cloned()
                .collect()
        };
        assert_eq!(strip(&prep.env), strip(&e));
        assert!(e.windows(2).all(|w| w[0].0 < w[1].0), "sorted, unique");
    }

    #[test]
    fn the_profile_goes_on_top_and_a_safe_start_leaves_frame_generation_out() {
        let (layout, mut s) = native_folder("env-native-profile");
        std::fs::create_dir_all(layout.bin()).unwrap();
        std::fs::write(layout.bin().join("csr.exe"), b"x").unwrap();
        std::fs::write(layout.bin().join("render.pack"), b"x").unwrap();
        let pc = Pc {
            cpu: CpuTier::Avx2,
            elevated: false,
        };
        use crate::config::profile;
        profile::set(&mut s.profile, "HUSTLER_FRAME_RATE", Some("30"));
        profile::set(&mut s.profile, "HUSTLER_FRAME_GENERATION", Some("2x"));
        profile::set(&mut s.profile, "HUSTLER_FRAME_GENERATOR", Some("xess"));
        profile::set(&mut s.profile, "HUSTLER_NO_VIGNETTE", Some("1"));
        s.player = "p2".into();
        s.console = Console::SeriesX;
        // Kept, but off: the preset alone.
        let off = plan(&s, &layout, Mode::Play, pc).unwrap().env;
        assert_eq!(get(&off, "HUSTLER_FRAME_RATE"), None);
        assert_eq!(get(&off, "HUSTLER_CONSOLE"), Some("series-x"));
        assert_eq!(get(&off, "HUSTLER_PROFILE"), Some("p2"));
        s.profile_on = true;
        profile::set(&mut s.profile, "LARP_SHIFT_SPRINT_TOGGLE", Some("1"));
        // Fields with a menu row go into the program's files (`native::start_rows`): no
        // variable fixes them, so the in-game menu still changes them.
        let on = plan(&s, &layout, Mode::Play, pc).unwrap().env;
        assert_eq!(get(&on, "HUSTLER_FRAME_RATE"), None);
        assert_eq!(get(&on, "HUSTLER_FRAME_GENERATION"), None);
        assert_eq!(get(&on, "HUSTLER_FRAME_GENERATOR"), None);
        assert_eq!(get(&on, "LARP_SHIFT_SPRINT_TOGGLE"), Some("1"));
        assert_eq!(s.profile_rows(false).len(), 4);
        let safe = plan(&s, &layout, Mode::SafePlay, pc).unwrap().env;
        assert_eq!(get(&safe, "HUSTLER_FRAME_GENERATION"), Some("off"));
        assert_eq!(get(&safe, "HUSTLER_FRAME_GENERATOR"), None);
        assert!(
            s.profile_rows(true)
                .iter()
                .all(|r| !r.2.starts_with("frame_gen"))
        );
        // No profile field keys the prepared pipelines: neither the frame cap nor the
        // screen effects (the engine's own way past each, not a change of what is translated).
        let program = layout.bin().join("csr.exe");
        let with = shader_key(&s, &program, CpuTier::Avx2);
        let mut t = s.clone();
        profile::set(&mut t.profile, "HUSTLER_FRAME_RATE", Some("60"));
        assert_eq!(shader_key(&t, &program, CpuTier::Avx2), with);
        for effect in [
            "HUSTLER_NO_VIGNETTE",
            "HUSTLER_NO_AIM_VIGNETTE",
            "HUSTLER_NO_HEAT_HAZE",
        ] {
            profile::set(&mut t.profile, effect, Some("1"));
            assert_eq!(shader_key(&t, &program, CpuTier::Avx2), with, "{effect}");
            profile::set(&mut t.profile, effect, None);
            assert_eq!(shader_key(&t, &program, CpuTier::Avx2), with, "{effect}");
        }
        // The driver does.
        let parts = key_parts(&s, &program, CpuTier::Avx2);
        let old = with_driver(parts.clone(), Some("32.0.1")).encode();
        let new = with_driver(parts.clone(), Some("32.0.2"));
        assert_eq!(why_changed(&old, true, &new), vec![Why::Driver]);
        assert_eq!(with_driver(parts.clone(), Some(" ")), parts);
    }
}
