//! "Get dependencies" and "Repair": the runtimes the native program loads
//! (Direct3D 12 Agility SDK, AMD FidelityFX, Intel XeSS, SDL3, NVIDIA DLSS on
//! an NVIDIA card, AMD's Ray Regeneration denoiser on an RX 9000 and, when
//! Windows lacks it, the Visual C++ runtime), from their vendors' own sites.
//!
//! Rules:
//! - Nothing is downloaded until the player presses Get dependencies or
//!   Repair. There is no check for new versions: what is fetched is what
//!   `dependencies.json` (built into the launcher) pins.
//! - Every download is an `https` address on a vendor's own host
//!   ([`VENDOR_HOSTS`]), with its size and SHA-256 pinned. A download is
//!   checked before anything is taken from it, and every file taken from it
//!   is checked again before it is put in place.
//! - Only the files the program needs are taken out of an archive.
//! - A file that is replaced goes to `deps-backup\<time>\` first.
//! - Get dependencies fetches what is missing or older than pinned; it leaves
//!   a file of the player's own that is as new or newer. Repair checks every
//!   file again and puts back the pinned one wherever a file differs.
//! - Every step is written to the launcher log.
//!
//! The idea (one button for every runtime, pinned and verified) comes from
//! vodka's launcher (GPL-3.0-or-later), written anew for csr.

use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use serde::Deserialize;
use sha2::{Digest, Sha256};

use crate::tools::launchlog;

/// The pinned list, as in the repository.
pub const MANIFEST: &str = include_str!("../../dependencies.json");

/// The only hosts a download may start on (redirects are the vendor's own;
/// the pinned hash decides).
pub const VENDOR_HOSTS: [&str; 3] = [
    "api.nuget.org",
    "github.com",
    "download.visualstudio.microsoft.com",
];

/// Where downloads wait until they are checked, beside the program.
pub const DOWNLOADS: &str = "downloads";
/// Where replaced files go, beside the program.
pub const BACKUP: &str = "deps-backup";

const STEP: &str = "deps";

#[derive(Clone, Debug, Deserialize)]
pub struct Manifest {
    pub schema: u32,
    pub items: Vec<Item>,
    #[serde(default)]
    pub bring_your_own: Vec<Own>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Item {
    pub id: String,
    pub name: String,
    pub vendor: String,
    pub version: String,
    pub page: String,
    /// Only the pinned file will do (a newer one counts as outdated).
    #[serde(default)]
    pub exact: bool,
    #[serde(default)]
    pub archive: Option<Source>,
    /// A runtime Windows keeps for every program: checked there, and
    /// installed by its vendor's installer (`files[0]`) when it is missing
    /// or too old.
    #[serde(default)]
    pub system: Option<System>,
    /// Only for one kind of card (one of [`CARDS`]): elsewhere it is not
    /// needed, so nothing of it is checked or fetched.
    #[serde(default)]
    pub card: Option<String>,
    pub files: Vec<Pinned>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Source {
    pub url: String,
    pub sha256: String,
    pub size: u64,
}

#[derive(Clone, Debug, Deserialize)]
pub struct System {
    pub files: Vec<String>,
    pub min_version: String,
    #[serde(default)]
    pub args: Vec<String>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Pinned {
    /// Beside the program, with `/` between folders.
    pub to: String,
    /// The member of the item's archive.
    #[serde(default)]
    pub from: Option<String>,
    /// Its own download (items without an archive).
    #[serde(default)]
    pub url: Option<String>,
    /// The file's own version (`a.b.c.d`), when it has one.
    #[serde(default)]
    pub version: Option<String>,
    pub size: u64,
    pub sha256: String,
}

/// What csr may not fetch for the player: listed with where it goes.
#[derive(Clone, Debug, Deserialize)]
pub struct Own {
    pub id: String,
    pub name: String,
    pub vendor: String,
    pub files: Vec<String>,
    pub page: String,
}

impl Manifest {
    pub fn parse(text: &str) -> Result<Self, String> {
        let m: Manifest = serde_json::from_str(text).map_err(|e| e.to_string())?;
        m.validate()?;
        Ok(m)
    }

    /// The built-in list.
    pub fn builtin() -> &'static Self {
        static BUILT_IN: std::sync::OnceLock<Manifest> = std::sync::OnceLock::new();
        BUILT_IN.get_or_init(|| {
            Self::parse(MANIFEST).expect("dependencies.json is checked by the tests")
        })
    }

    fn validate(&self) -> Result<(), String> {
        if self.schema != 1 {
            return Err(format!("schema {} is not known", self.schema));
        }
        for item in &self.items {
            let bad = |what: &str| Err(format!("{}: {what}", item.id));
            if !is_page_url(&item.page) {
                return bad("page is not https");
            }
            if let Some(a) = &item.archive {
                check_source(&a.url, &a.sha256, a.size).or_else(|e| bad(&e))?;
            }
            if item.files.is_empty() {
                return bad("no files");
            }
            if item.card.as_deref().is_some_and(|c| !CARDS.contains(&c)) {
                return bad("card is not known");
            }
            if item.system.is_some() && item.files.len() != 1 {
                return bad("a system runtime has exactly one installer");
            }
            for f in &item.files {
                if !safe_relative(&f.to) {
                    return bad(&format!("{} is not a plain path beside the program", f.to));
                }
                match (&item.archive, &f.from, &f.url) {
                    (Some(_), Some(from), None) if !from.is_empty() => {}
                    (None, None, Some(url)) => {
                        check_source(url, &f.sha256, f.size).or_else(|e| bad(&e))?
                    }
                    _ => return bad(&format!("{}: needs either a member or its own url", f.to)),
                }
                if !is_sha256(&f.sha256) || f.size == 0 {
                    return bad(&format!("{}: hash or size", f.to));
                }
                if let Some(v) = &f.version
                    && parse_version(v).is_none()
                {
                    return bad(&format!("{}: version {v}", f.to));
                }
            }
            if let Some(s) = &item.system
                && parse_version(&s.min_version).is_none()
            {
                return bad("min_version");
            }
        }
        for own in &self.bring_your_own {
            if !is_page_url(&own.page) || !own.files.iter().all(|f| safe_relative(f)) {
                return Err(format!("{}: page or files", own.id));
            }
        }
        Ok(())
    }
}

fn check_source(url: &str, sha: &str, size: u64) -> Result<(), String> {
    if !is_download_url(url) {
        return Err(format!("{url} is not on a vendor's host"));
    }
    if !is_sha256(sha) || size == 0 {
        return Err(format!("{url}: hash or size"));
    }
    Ok(())
}

/// `https://<vendor host>/...`: where a download may start.
pub fn is_download_url(url: &str) -> bool {
    split_url(url).is_some_and(|(host, _)| VENDOR_HOSTS.contains(&host.as_str()))
}

/// A vendor's page, shown and opened only when the player clicks it.
pub fn is_page_url(url: &str) -> bool {
    is_download_url(url)
        || split_url(url).is_some_and(|(host, _)| {
            [
                "www.nuget.org",
                "learn.microsoft.com",
                "developer.nvidia.com",
            ]
            .contains(&host.as_str())
        })
}

/// Host and path of an `https` address (no port, user or fragment).
fn split_url(url: &str) -> Option<(String, String)> {
    let rest = url.strip_prefix("https://")?;
    let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
    let ok = !host.is_empty()
        && host
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-');
    (ok && !path.contains('#') && !url.chars().any(char::is_whitespace))
        .then(|| (host.to_ascii_lowercase(), format!("/{path}")))
}

fn is_sha256(s: &str) -> bool {
    s.len() == 64 && s.chars().all(|c| c.is_ascii_hexdigit())
}

/// A relative path with plain parts only (no `..`, drive or root).
fn safe_relative(p: &str) -> bool {
    !p.is_empty()
        && !p.contains('\\')
        && !p.contains(':')
        && Path::new(p)
            .components()
            .all(|c| matches!(c, Component::Normal(_)))
}

fn parse_version(v: &str) -> Option<[u16; 4]> {
    let mut out = [0u16; 4];
    let parts: Vec<&str> = v.split('.').collect();
    if parts.is_empty() || parts.len() > 4 {
        return None;
    }
    for (i, p) in parts.iter().enumerate() {
        out[i] = p.trim().parse().ok()?;
    }
    Some(out)
}

fn version_text(v: [u16; 4]) -> String {
    format!("{}.{}.{}.{}", v[0], v[1], v[2], v[3])
}

/// The state of one file or one item, worst last.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum State {
    /// For another maker's cards: left alone.
    NotNeeded,
    /// Exactly the pinned file.
    Ok,
    /// Not the pinned file, but one of the same or a newer version (the
    /// player's own, or Windows' own runtime).
    Present,
    /// Older than pinned (or not the one an exact item needs).
    Outdated,
    Missing,
    /// Could not be read, or the last attempt failed.
    Failed,
}

impl State {
    pub fn key(self) -> &'static str {
        match self {
            State::NotNeeded => "deps.state.not_needed",
            State::Ok => "deps.state.ok",
            State::Present => "deps.state.present",
            State::Outdated => "deps.state.outdated",
            State::Missing => "deps.state.missing",
            State::Failed => "deps.state.failed",
        }
    }

    pub fn word(self) -> &'static str {
        match self {
            State::NotNeeded => "not needed",
            State::Ok => "ok",
            State::Present => "present",
            State::Outdated => "outdated",
            State::Missing => "missing",
            State::Failed => "failed",
        }
    }
}

#[derive(Clone, Debug)]
pub struct FileCheck {
    pub to: String,
    pub state: State,
    /// The version found, when the file has one.
    pub found: Option<String>,
    pub note: String,
}

#[derive(Clone, Debug)]
pub struct ItemCheck {
    pub id: String,
    pub state: State,
    /// A Windows runtime: Repair leaves it alone while Windows' own will do.
    pub system: bool,
    pub files: Vec<FileCheck>,
}

/// What a press does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// Fetch what is missing, failed or older than pinned.
    Get,
    /// Put back the pinned file wherever a file is not exactly it.
    Repair,
}

impl Mode {
    pub fn word(self) -> &'static str {
        match self {
            Mode::Get => "get dependencies",
            Mode::Repair => "repair",
        }
    }

    fn wants(self, s: State) -> bool {
        match self {
            Mode::Get => s >= State::Outdated,
            Mode::Repair => s > State::Ok,
        }
    }
}

/// Reads a file's version (`VS_FIXEDFILEINFO`).
#[cfg(windows)]
pub fn file_version(path: &Path) -> Option<[u16; 4]> {
    use std::os::windows::ffi::OsStrExt;
    use windows::Win32::Storage::FileSystem::{
        GetFileVersionInfoSizeW, GetFileVersionInfoW, VS_FIXEDFILEINFO, VerQueryValueW,
    };
    use windows::core::{PCWSTR, w};
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    // SAFETY: a terminated name; the buffer is as long as Windows says.
    unsafe {
        let len = GetFileVersionInfoSizeW(PCWSTR(wide.as_ptr()), None);
        if len == 0 {
            return None;
        }
        let mut data = vec![0u8; len as usize];
        GetFileVersionInfoW(PCWSTR(wide.as_ptr()), None, len, data.as_mut_ptr().cast()).ok()?;
        let mut info: *mut core::ffi::c_void = std::ptr::null_mut();
        let mut size = 0u32;
        if !VerQueryValueW(data.as_ptr().cast(), w!("\\"), &mut info, &mut size).as_bool()
            || info.is_null()
            || (size as usize) < std::mem::size_of::<VS_FIXEDFILEINFO>()
        {
            return None;
        }
        let f = &*(info as *const VS_FIXEDFILEINFO);
        if f.dwSignature != 0xFEEF_04BD {
            return None;
        }
        Some([
            (f.dwFileVersionMS >> 16) as u16,
            f.dwFileVersionMS as u16,
            (f.dwFileVersionLS >> 16) as u16,
            f.dwFileVersionLS as u16,
        ])
    }
}

#[cfg(not(windows))]
pub fn file_version(_: &Path) -> Option<[u16; 4]> {
    None
}

/// Windows' own folder of runtimes (`System32`).
pub fn system_folder() -> PathBuf {
    let root = std::env::var_os("SystemRoot")
        .or_else(|| std::env::var_os("windir"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
    root.join("System32")
}

/// Where a pinned file goes beside the program.
pub fn target(bin: &Path, to: &str) -> PathBuf {
    to.split('/')
        .fold(bin.to_path_buf(), |p, part| p.join(part))
}

fn sha256_of(path: &Path) -> io::Result<String> {
    crate::tools::verify::sha256_file(path)
}

/// One file against its pin.
fn check_file(
    path: &Path,
    pin: &Pinned,
    exact: bool,
    version: impl Fn(&Path) -> Option<[u16; 4]>,
) -> FileCheck {
    let mut c = FileCheck {
        to: pin.to.clone(),
        state: State::Missing,
        found: None,
        note: String::new(),
    };
    if !path.is_file() {
        return c;
    }
    match sha256_of(path) {
        Ok(h) if h.eq_ignore_ascii_case(&pin.sha256) => c.state = State::Ok,
        Ok(_) => {
            let found = version(path);
            c.found = found.map(version_text);
            let wanted = pin.version.as_deref().and_then(parse_version);
            c.state = match (found, wanted) {
                (Some(f), Some(w)) if !exact && f >= w => State::Present,
                // A file without a version (a licence text) of another kind
                // is the player's own: kept by Get, put back by Repair.
                (None, None) if !exact => State::Present,
                _ => State::Outdated,
            };
        }
        Err(e) => {
            c.state = State::Failed;
            c.note = e.to_string();
        }
    }
    c
}

/// The kinds of card an item may be only for (`card`): NVIDIA's (DLSS), and
/// AMD's RDNA 4, the Radeon RX 9000 (FSR Ray Regeneration's denoiser, which
/// AMD's runtime runs on no other card).
pub const CARDS: [&str; 2] = ["nvidia", "amd-rdna4"];

/// The kinds of [`CARDS`] this PC has.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Cards {
    pub nvidia: bool,
    pub amd_rdna4: bool,
}

impl Cards {
    /// Whether an item for `card` is needed here (an unknown kind: no).
    pub fn has(self, card: &str) -> bool {
        match card {
            "nvidia" => self.nvidia,
            "amd-rdna4" => self.amd_rdna4,
            _ => false,
        }
    }
}

/// Every item's state beside the program in `bin`.
/// `cards`: the PC's kinds of card (items for another are skipped).
pub fn check(manifest: &Manifest, bin: &Path, cards: Cards) -> Vec<ItemCheck> {
    for_card(
        manifest,
        check_with(manifest, bin, &system_folder(), file_version),
        cards,
    )
}

/// Items for a card the PC does not have become [`State::NotNeeded`].
fn for_card(manifest: &Manifest, mut checks: Vec<ItemCheck>, cards: Cards) -> Vec<ItemCheck> {
    for c in &mut checks {
        let item = manifest.items.iter().find(|i| i.id == c.id);
        if item
            .and_then(|i| i.card.as_deref())
            .is_some_and(|card| !cards.has(card))
        {
            c.state = State::NotNeeded;
            for f in &mut c.files {
                f.state = State::NotNeeded;
            }
        }
    }
    checks
}

fn check_with(
    manifest: &Manifest,
    bin: &Path,
    system: &Path,
    version: impl Fn(&Path) -> Option<[u16; 4]> + Copy,
) -> Vec<ItemCheck> {
    manifest
        .items
        .iter()
        .map(|item| {
            let files: Vec<FileCheck> = match &item.system {
                Some(sys) => check_system(sys, system, version),
                None => item
                    .files
                    .iter()
                    .map(|f| check_file(&target(bin, &f.to), f, item.exact, version))
                    .collect(),
            };
            let state = files.iter().map(|f| f.state).max().unwrap_or(State::Ok);
            ItemCheck {
                id: item.id.clone(),
                state,
                system: item.system.is_some(),
                files,
            }
        })
        .collect()
}

/// A Windows runtime: every file there and at least `min_version`.
fn check_system(
    sys: &System,
    folder: &Path,
    version: impl Fn(&Path) -> Option<[u16; 4]>,
) -> Vec<FileCheck> {
    let min = parse_version(&sys.min_version).unwrap_or_default();
    sys.files
        .iter()
        .map(|name| {
            let path = folder.join(name);
            let found = path.is_file().then(|| version(&path)).flatten();
            let state = match (path.is_file(), found) {
                (false, _) => State::Missing,
                (true, Some(v)) if v >= min => State::Present,
                (true, _) => State::Outdated,
            };
            FileCheck {
                to: name.clone(),
                state,
                found: found.map(version_text),
                note: String::new(),
            }
        })
        .collect()
}

/// The ids a press of `mode` works on.
pub fn plan(checks: &[ItemCheck], mode: Mode) -> Vec<String> {
    checks
        .iter()
        .filter(|c| {
            if c.system {
                c.state >= State::Outdated
            } else {
                mode.wants(c.state)
            }
        })
        .map(|c| c.id.clone())
        .collect()
}

/// Shared with the window while a press runs.
#[derive(Clone, Debug, Default)]
pub struct Progress {
    pub item: String,
    pub file: String,
    pub done: u64,
    pub total: u64,
    /// Items finished of `items`.
    pub finished: usize,
    pub items: usize,
}

pub type Shared = Arc<Mutex<Progress>>;

/// How one item ended.
#[derive(Clone, Debug)]
pub struct Outcome {
    pub id: String,
    pub result: Result<String, String>,
}

/// A download: calls `sink` with each piece; `total` is told once known.
pub type Fetch<'a> = &'a dyn Fn(
    &str,
    &mut dyn FnMut(u64),
    &mut dyn FnMut(&[u8]) -> Result<(), String>,
) -> Result<(), String>;

/// Runs an installer with its arguments, giving its exit code.
pub type Install<'a> = &'a dyn Fn(&Path, &[String]) -> Result<i32, String>;

pub struct Job<'a> {
    pub manifest: &'a Manifest,
    pub bin: &'a Path,
    pub mode: Mode,
    pub progress: &'a Shared,
    pub cancel: &'a AtomicBool,
    pub fetch: Fetch<'a>,
    pub install: Install<'a>,
    /// Time stamp for the backup folder.
    pub stamp: String,
}

const CANCELLED: &str = "cancelled";

impl Job<'_> {
    /// Works through `ids` in the manifest's order; stops at a cancel.
    pub fn run(&self, checks: &[ItemCheck], ids: &[String]) -> Vec<Outcome> {
        let items: Vec<&Item> = self
            .manifest
            .items
            .iter()
            .filter(|i| ids.contains(&i.id))
            .collect();
        if let Ok(mut p) = self.progress.lock() {
            *p = Progress {
                items: items.len(),
                ..Progress::default()
            };
        }
        launchlog::info(
            STEP,
            &format!(
                "{} pressed: {} of {} to do ({})",
                self.mode.word(),
                items.len(),
                self.manifest.items.len(),
                ids.join(", ")
            ),
        );
        let mut out = Vec::new();
        for item in items {
            if self.cancel.load(Ordering::Relaxed) {
                out.push(Outcome {
                    id: item.id.clone(),
                    result: Err(CANCELLED.into()),
                });
                continue;
            }
            if let Ok(mut p) = self.progress.lock() {
                p.item = item.name.clone();
                p.file.clear();
                p.done = 0;
                p.total = 0;
            }
            let check = checks.iter().find(|c| c.id == item.id);
            let result = self.item(item, check);
            match &result {
                Ok(t) => launchlog::info(STEP, &format!("{}: {t}", item.id)),
                Err(e) if e == CANCELLED => {
                    launchlog::warn(STEP, &format!("{}: cancelled", item.id))
                }
                Err(e) => launchlog::error(STEP, &format!("{}: failed: {e}", item.id)),
            }
            out.push(Outcome {
                id: item.id.clone(),
                result,
            });
            if let Ok(mut p) = self.progress.lock() {
                p.finished += 1;
            }
        }
        // Nothing half-done stays behind.
        let _ = fs::remove_dir_all(self.bin.join(DOWNLOADS).join("partial"));
        out
    }

    fn item(&self, item: &Item, check: Option<&ItemCheck>) -> Result<String, String> {
        if item.system.is_some() {
            return self.system(item);
        }
        // The files this press replaces.
        let wanted: Vec<&Pinned> = item
            .files
            .iter()
            .filter(|f| {
                let state = check
                    .and_then(|c| c.files.iter().find(|x| x.to == f.to))
                    .map_or(State::Missing, |x| x.state);
                self.mode.wants(state)
            })
            .collect();
        if wanted.is_empty() {
            return Ok("nothing to do".into());
        }
        let partial = self.bin.join(DOWNLOADS).join("partial");
        fs::create_dir_all(&partial).map_err(|e| format!("{}: {e}", partial.display()))?;
        let mut placed = Vec::new();
        if let Some(a) = &item.archive {
            let file = partial.join(format!("{}.download", item.id));
            self.download(&a.url, &a.sha256, a.size, &file, "")?;
            let mut zip = zip::ZipArchive::new(File::open(&file).map_err(|e| e.to_string())?)
                .map_err(|e| format!("not an archive: {e}"))?;
            for f in &wanted {
                let from = f.from.as_deref().unwrap_or_default();
                let tmp = partial.join(format!("{}.{}", item.id, placed.len()));
                {
                    let mut member = zip
                        .by_name(from)
                        .map_err(|e| format!("{from} is not in the archive: {e}"))?;
                    let mut w = Pinner::create(&tmp, f.size)?;
                    let mut buf = vec![0u8; 1 << 16];
                    loop {
                        let n = member.read(&mut buf).map_err(|e| format!("{from}: {e}"))?;
                        if n == 0 {
                            break;
                        }
                        w.write(&buf[..n])?;
                    }
                    w.finish(&f.sha256, from)?;
                }
                self.place(&tmp, f)?;
                placed.push(f.to.clone());
            }
            let _ = fs::remove_file(&file);
        } else {
            for f in &wanted {
                let url = f.url.as_deref().unwrap_or_default();
                let tmp = partial.join(format!("{}.{}", item.id, placed.len()));
                self.download(url, &f.sha256, f.size, &tmp, &f.to)?;
                self.place(&tmp, f)?;
                placed.push(f.to.clone());
            }
        }
        Ok(format!(
            "{} {} put in place: {}",
            item.name,
            item.version,
            placed.join(", ")
        ))
    }

    /// Downloads `url` into `file`, checking size and hash on the way.
    fn download(
        &self,
        url: &str,
        sha: &str,
        size: u64,
        file: &Path,
        label: &str,
    ) -> Result<(), String> {
        if !is_download_url(url) {
            return Err(format!("{url} is not on a vendor's host"));
        }
        launchlog::info(STEP, &format!("download {url} ({size} bytes)"));
        if let Ok(mut p) = self.progress.lock() {
            p.file = label.to_string();
            p.done = 0;
            p.total = size;
        }
        let mut w = Pinner::create(file, size)?;
        let progress = self.progress;
        let cancel = self.cancel;
        let mut on_total = |t: u64| {
            if t != size {
                launchlog::warn(
                    STEP,
                    &format!("{url}: the server says {t} bytes, pinned {size}"),
                );
            }
        };
        let mut sink = |piece: &[u8]| -> Result<(), String> {
            if cancel.load(Ordering::Relaxed) {
                return Err(CANCELLED.into());
            }
            w.write(piece)?;
            if let Ok(mut p) = progress.lock() {
                p.done += piece.len() as u64;
            }
            Ok(())
        };
        let got = (self.fetch)(url, &mut on_total, &mut sink);
        if let Err(e) = got {
            drop(w);
            let _ = fs::remove_file(file);
            return Err(e);
        }
        w.finish(sha, url).inspect_err(|_| {
            let _ = fs::remove_file(file);
        })?;
        launchlog::info(STEP, &format!("checked {url}: SHA-256 {sha}"));
        Ok(())
    }

    /// Puts a checked file in place; what it replaces goes to the backup.
    fn place(&self, tmp: &Path, pin: &Pinned) -> Result<(), String> {
        let dest = target(self.bin, &pin.to);
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
        }
        if dest.is_file() {
            let keep = target(&self.bin.join(BACKUP).join(&self.stamp), &pin.to);
            if let Some(parent) = keep.parent() {
                fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            fs::rename(&dest, &keep).map_err(|e| {
                format!(
                    "{} could not be moved aside (is the game running?): {e}",
                    pin.to
                )
            })?;
            launchlog::info(
                STEP,
                &format!("kept the old {} in {BACKUP}\\{}", pin.to, self.stamp),
            );
        }
        fs::rename(tmp, &dest).map_err(|e| format!("{}: {e}", pin.to))?;
        launchlog::info(STEP, &format!("placed {} (SHA-256 {})", pin.to, pin.sha256));
        Ok(())
    }

    /// The vendor's installer of a Windows runtime: downloaded, checked, run.
    fn system(&self, item: &Item) -> Result<String, String> {
        let Some(sys) = &item.system else {
            return Err("not a system runtime".into());
        };
        let pin = &item.files[0];
        let url = pin.url.as_deref().unwrap_or_default();
        let dest = target(self.bin, &pin.to);
        let have =
            dest.is_file() && sha256_of(&dest).is_ok_and(|h| h.eq_ignore_ascii_case(&pin.sha256));
        if !have {
            let partial = self.bin.join(DOWNLOADS).join("partial");
            fs::create_dir_all(&partial).map_err(|e| e.to_string())?;
            let tmp = partial.join(format!("{}.download", item.id));
            self.download(url, &pin.sha256, pin.size, &tmp, &pin.to)?;
            if let Some(parent) = dest.parent() {
                fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            let _ = fs::remove_file(&dest);
            fs::rename(&tmp, &dest).map_err(|e| e.to_string())?;
        }
        if self.cancel.load(Ordering::Relaxed) {
            return Err(CANCELLED.into());
        }
        launchlog::info(STEP, &format!("start {} {}", pin.to, sys.args.join(" ")));
        let code = (self.install)(&dest, &sys.args)?;
        // 1638: a newer one is installed; 3010: Windows wants a restart.
        match code {
            0 => Ok(format!("{} {} installed", item.name, item.version)),
            1638 => Ok(format!("{}: a newer one was already installed", item.name)),
            3010 | 1641 => Ok(format!(
                "{} {} installed; Windows wants a restart",
                item.name, item.version
            )),
            1602 => Err("the installer was cancelled".into()),
            c => Err(format!("the installer ended with {c}")),
        }
    }
}

/// Writes a download, refusing more than the pinned size, and checks size
/// and hash at the end.
struct Pinner {
    file: File,
    hash: Sha256,
    written: u64,
    size: u64,
}

impl Pinner {
    fn create(path: &Path, size: u64) -> Result<Self, String> {
        let file = File::create(path).map_err(|e| format!("{}: {e}", path.display()))?;
        Ok(Self {
            file,
            hash: Sha256::new(),
            written: 0,
            size,
        })
    }

    fn write(&mut self, piece: &[u8]) -> Result<(), String> {
        self.written += piece.len() as u64;
        if self.written > self.size {
            return Err(format!("more than the pinned {} bytes", self.size));
        }
        self.hash.update(piece);
        self.file.write_all(piece).map_err(|e| e.to_string())
    }

    fn finish(mut self, sha: &str, what: &str) -> Result<(), String> {
        self.file.flush().map_err(|e| e.to_string())?;
        self.file.sync_all().map_err(|e| e.to_string())?;
        if self.written != self.size {
            return Err(format!(
                "{what}: {} bytes, pinned {}",
                self.written, self.size
            ));
        }
        let got: String = self
            .hash
            .finalize()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        if !got.eq_ignore_ascii_case(sha) {
            return Err(format!("{what}: SHA-256 {got}, pinned {sha}"));
        }
        Ok(())
    }
}

/// Without internet: where each file comes from and where it goes.
pub fn offline_text(manifest: &Manifest, checks: &[ItemCheck], bin: &Path, all: bool) -> String {
    let mut s = String::new();
    for item in &manifest.items {
        let check = checks.iter().find(|c| c.id == item.id);
        let state = check.map_or(State::Missing, |c| c.state);
        if !all && state < State::Outdated {
            continue;
        }
        s.push_str(&format!(
            "{} {} ({}): {}\n",
            item.name, item.version, item.vendor, item.page
        ));
        if let Some(sys) = &item.system {
            let f = &item.files[0];
            s.push_str(&format!(
                "  download {}\n  SHA-256 {}\n  run it ({}); it puts {} in {}\n",
                f.url.as_deref().unwrap_or_default(),
                f.sha256,
                sys.args.join(" "),
                sys.files.join(", "),
                system_folder().display()
            ));
            continue;
        }
        if let Some(a) = &item.archive {
            s.push_str(&format!("  download {}\n  SHA-256 {}\n", a.url, a.sha256));
        }
        for f in &item.files {
            let dest = target(bin, &f.to);
            match (&f.from, &f.url) {
                (Some(from), _) => s.push_str(&format!("  take {from} -> {}\n", dest.display())),
                (None, Some(url)) => {
                    s.push_str(&format!("  download {url}\n    -> {}\n", dest.display()))
                }
                _ => {}
            }
            s.push_str(&format!("    SHA-256 {}\n", f.sha256));
        }
    }
    for own in &manifest.bring_your_own {
        s.push_str(&format!(
            "{} ({}): bring your own from {}\n",
            own.name, own.vendor, own.page
        ));
        for f in &own.files {
            s.push_str(&format!("  -> {}\n", target(bin, f).display()));
        }
    }
    s
}

/// One line per item, for the log after a check.
pub fn summary(checks: &[ItemCheck]) -> String {
    checks
        .iter()
        .map(|c| format!("{} {}", c.id, c.state.word()))
        .collect::<Vec<_>>()
        .join(", ")
}

/// Downloads over Windows' own HTTPS (WinHTTP: the system's proxy and
/// certificates). Redirects stay on https.
#[cfg(windows)]
pub fn winhttp_fetch(
    url: &str,
    on_total: &mut dyn FnMut(u64),
    sink: &mut dyn FnMut(&[u8]) -> Result<(), String>,
) -> Result<(), String> {
    use windows::Win32::Networking::WinHttp::*;
    use windows::core::{HSTRING, PCWSTR, w};

    struct Handle(*mut core::ffi::c_void);
    impl Drop for Handle {
        fn drop(&mut self) {
            if !self.0.is_null() {
                // SAFETY: a handle WinHTTP gave, closed once.
                unsafe {
                    let _ = WinHttpCloseHandle(self.0);
                }
            }
        }
    }
    let os = |what: &str| format!("{what}: {}", io::Error::last_os_error());
    let (host, path) = split_url(url).ok_or_else(|| format!("{url} is not an https address"))?;
    // SAFETY: WinHTTP's documented calls, every handle closed by `Handle`.
    unsafe {
        let session = Handle(WinHttpOpen(
            w!("csr"),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            PCWSTR::null(),
            PCWSTR::null(),
            0,
        ));
        if session.0.is_null() {
            return Err(os("WinHTTP"));
        }
        let protocols = (WINHTTP_FLAG_SECURE_PROTOCOL_TLS1_2 | WINHTTP_FLAG_SECURE_PROTOCOL_TLS1_3)
            .to_le_bytes();
        // Older Windows has no TLS 1.3 there: then its default stays.
        let _ = WinHttpSetOption(
            Some(session.0),
            WINHTTP_OPTION_SECURE_PROTOCOLS,
            Some(&protocols),
        );
        let policy = WINHTTP_OPTION_REDIRECT_POLICY_DISALLOW_HTTPS_TO_HTTP.to_le_bytes();
        let _ = WinHttpSetOption(
            Some(session.0),
            WINHTTP_OPTION_REDIRECT_POLICY,
            Some(&policy),
        );
        let _ = WinHttpSetTimeouts(session.0, 30_000, 30_000, 30_000, 60_000);
        let connect = Handle(WinHttpConnect(
            session.0,
            &HSTRING::from(host.as_str()),
            443,
            0,
        ));
        if connect.0.is_null() {
            return Err(os(&host));
        }
        let request = Handle(WinHttpOpenRequest(
            connect.0,
            w!("GET"),
            &HSTRING::from(path.as_str()),
            PCWSTR::null(),
            PCWSTR::null(),
            std::ptr::null(),
            WINHTTP_FLAG_SECURE,
        ));
        if request.0.is_null() {
            return Err(os(url));
        }
        WinHttpSendRequest(request.0, None, None, 0, 0, 0).map_err(|e| format!("{host}: {e}"))?;
        WinHttpReceiveResponse(request.0, std::ptr::null_mut())
            .map_err(|e| format!("{host}: {e}"))?;
        let number = |what: u32| -> Option<u64> {
            let mut v = 0u32;
            let mut len = 4u32;
            WinHttpQueryHeaders(
                request.0,
                what | WINHTTP_QUERY_FLAG_NUMBER,
                PCWSTR::null(),
                Some((&mut v as *mut u32).cast()),
                &mut len,
                std::ptr::null_mut(),
            )
            .ok()
            .map(|_| u64::from(v))
        };
        let status = number(WINHTTP_QUERY_STATUS_CODE).unwrap_or(0);
        if status != 200 {
            return Err(format!("{host} answered {status}"));
        }
        if let Some(t) = number(WINHTTP_QUERY_CONTENT_LENGTH) {
            on_total(t);
        }
        let mut buf = vec![0u8; 1 << 16];
        loop {
            let mut read = 0u32;
            WinHttpReadData(
                request.0,
                buf.as_mut_ptr().cast(),
                buf.len() as u32,
                &mut read,
            )
            .map_err(|e| format!("{host}: {e}"))?;
            if read == 0 {
                return Ok(());
            }
            sink(&buf[..read as usize])?;
        }
    }
}

#[cfg(not(windows))]
pub fn winhttp_fetch(
    url: &str,
    _: &mut dyn FnMut(u64),
    _: &mut dyn FnMut(&[u8]) -> Result<(), String>,
) -> Result<(), String> {
    Err(format!("{url}: downloads need Windows"))
}

/// Starts an installer and waits for it (Windows asks for permission).
pub fn run_installer(path: &Path, args: &[String]) -> Result<i32, String> {
    std::process::Command::new(path)
        .args(args)
        .status()
        .map(|s| s.code().unwrap_or(-1))
        .map_err(|e| format!("{}: {e}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fsutil::test_dir;

    fn sha(b: &[u8]) -> String {
        Sha256::digest(b)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect()
    }

    #[test]
    fn the_builtin_list_is_valid_and_vendor_only() {
        let m = Manifest::builtin().clone();
        assert!(m.items.iter().any(|i| i.id == "agility"));
        for id in ["agility", "fsr", "xess", "sdl", "vcredist"] {
            assert!(m.items.iter().any(|i| i.id == id), "{id}");
        }
        for item in &m.items {
            if let Some(a) = &item.archive {
                assert!(VENDOR_HOSTS.contains(&split_url(&a.url).unwrap().0.as_str()));
            }
            for f in &item.files {
                if let Some(u) = &f.url {
                    assert!(
                        VENDOR_HOSTS.contains(&split_url(u).unwrap().0.as_str()),
                        "{u}"
                    );
                }
            }
        }
        // What the native program loads, where it looks.
        let all: Vec<&str> = m
            .items
            .iter()
            .flat_map(|i| i.files.iter().map(|f| f.to.as_str()))
            .collect();
        for want in [
            "D3D12/D3D12Core.dll",
            "D3D12/d3d12SDKLayers.dll",
            "fsr/amd_fidelityfx_loader_dx12.dll",
            "fsr/amd_fidelityfx_upscaler_dx12.dll",
            "fsr/amd_fidelityfx_framegeneration_dx12.dll",
            "xess/libxess.dll",
            "xess/libxess_fg.dll",
            "xess/libxell.dll",
            "SDL3.dll",
        ] {
            assert!(all.contains(&want), "{want}");
        }
        // The Agility SDK version is the one the program asks for (620).
        let agility = m.items.iter().find(|i| i.id == "agility").unwrap();
        assert!(agility.exact && agility.version.starts_with("1.620."));
        // DLSS comes from NVIDIA's own release, only on an NVIDIA card.
        let dlss = m.items.iter().find(|i| i.id == "dlss").unwrap();
        assert_eq!(dlss.card.as_deref(), Some("nvidia"));
        let names: Vec<&str> = dlss.files.iter().map(|f| f.to.as_str()).collect();
        for want in [
            "dlss/nvngx_dlss.dll",
            "dlss/nvngx_dlssd.dll",
            "dlss/nvngx_dlssg.dll",
        ] {
            assert!(names.contains(&want), "{want}");
        }
    }

    #[test]
    fn nvidia_items_are_not_needed_elsewhere() {
        let m = Manifest::builtin();
        let bin = std::env::temp_dir().join(format!("csr-deps-card-{}", std::process::id()));
        let amd = for_card(m, check_with(m, &bin, &bin, |_| None), Cards::default());
        let dlss = amd.iter().find(|c| c.id == "dlss").unwrap();
        assert_eq!(dlss.state, State::NotNeeded);
        assert!(!plan(&amd, Mode::Get).contains(&"dlss".to_string()));
        assert!(!plan(&amd, Mode::Repair).contains(&"dlss".to_string()));
        let nv = for_card(
            m,
            check_with(m, &bin, &bin, |_| None),
            Cards {
                nvidia: true,
                amd_rdna4: false,
            },
        );
        assert!(plan(&nv, Mode::Get).contains(&"dlss".to_string()));
        assert!(!plan(&nv, Mode::Get).contains(&"fsr-denoiser".to_string()));
    }

    /// AMD's denoiser (FSR Ray Regeneration) only on an RX 9000: an RX 6000
    /// or 7000 (as here) and NVIDIA's cards leave it alone, Get fetches it
    /// on an RX 9000, from AMD's own release beside the other FSR files.
    #[test]
    fn the_denoiser_is_for_an_rx_9000_only() {
        let m = Manifest::builtin();
        let item = m.items.iter().find(|i| i.id == "fsr-denoiser").unwrap();
        assert_eq!(
            (item.card.as_deref(), item.vendor.as_str()),
            (Some("amd-rdna4"), "AMD")
        );
        let file = &item.files[0];
        assert_eq!(file.to, "fsr/amd_fidelityfx_denoiser_dx12.dll");
        assert_eq!(
            (file.size, file.version.as_deref()),
            (8993552, Some("1.2.1.4555"))
        );
        let fsr = m.items.iter().find(|i| i.id == "fsr").unwrap();
        let commit = |url: &str| url.split('/').nth(6).map(str::to_owned);
        assert_eq!(
            commit(file.url.as_deref().unwrap()),
            commit(fsr.files[0].url.as_deref().unwrap())
        );
        assert!(
            file.url
                .as_deref()
                .unwrap()
                .ends_with("/Kits/FidelityFX/signedbin/amd_fidelityfx_denoiser_dx12.dll")
        );
        let bin = std::env::temp_dir().join(format!("csr-deps-rdna4-{}", std::process::id()));
        for cards in [
            Cards::default(),
            Cards {
                nvidia: true,
                amd_rdna4: false,
            },
        ] {
            let checks = for_card(m, check_with(m, &bin, &bin, |_| None), cards);
            let c = checks.iter().find(|c| c.id == "fsr-denoiser").unwrap();
            assert_eq!(c.state, State::NotNeeded, "{cards:?}");
            assert!(!plan(&checks, Mode::Get).contains(&"fsr-denoiser".to_string()));
            assert!(!plan(&checks, Mode::Repair).contains(&"fsr-denoiser".to_string()));
            // (The FSR files themselves are for every card.)
            assert!(plan(&checks, Mode::Get).contains(&"fsr".to_string()));
        }
        let rdna4 = for_card(
            m,
            check_with(m, &bin, &bin, |_| None),
            Cards {
                nvidia: false,
                amd_rdna4: true,
            },
        );
        assert!(plan(&rdna4, Mode::Get).contains(&"fsr-denoiser".to_string()));
        assert!(!plan(&rdna4, Mode::Get).contains(&"dlss".to_string()));
        assert!(
            Cards {
                nvidia: true,
                amd_rdna4: true
            }
            .has("amd-rdna4")
                && !Cards::default().has("amd-rdna4")
                && !Cards {
                    nvidia: true,
                    amd_rdna4: true
                }
                .has("intel")
        );
    }

    #[test]
    fn a_card_kind_not_known_is_refused() {
        let list = |card: &str| {
            format!(
                r#"{{"schema":1,"items":[{{"id":"x","name":"x","vendor":"v","version":"1","page":"https://github.com/a","card":"{card}",
                "files":[{{"to":"x.dll","url":"https://github.com/a/b","size":1,"sha256":"{}"}}]}}]}}"#,
                "a".repeat(64)
            )
        };
        assert!(Manifest::parse(&list("nvidia")).is_ok());
        assert!(Manifest::parse(&list("amd-rdna4")).is_ok());
        assert!(Manifest::parse(&list("amd")).is_err());
        assert!(Manifest::parse(&list("rdna4")).is_err());
    }

    #[test]
    fn bad_lists_are_refused() {
        let base = |url: &str, to: &str| {
            format!(
                r#"{{"schema":1,"items":[{{"id":"x","name":"x","vendor":"v","version":"1","page":"https://github.com/a",
                "files":[{{"to":"{to}","url":"{url}","size":1,"sha256":"{}"}}]}}]}}"#,
                "a".repeat(64)
            )
        };
        assert!(Manifest::parse(&base("https://github.com/a/b", "x.dll")).is_ok());
        assert!(Manifest::parse(&base("http://github.com/a/b", "x.dll")).is_err());
        assert!(Manifest::parse(&base("https://example.com/b", "x.dll")).is_err());
        assert!(Manifest::parse(&base("https://github.com/a/b", "../x.dll")).is_err());
        assert!(Manifest::parse(&base("https://github.com/a/b", "C:/x.dll")).is_err());
        assert!(Manifest::parse(&base("https://github.com/a/b", "/x.dll")).is_err());
        assert!(Manifest::parse(&base("https://github.com.evil.io/a", "x.dll")).is_err());
    }

    fn zip_of(name: &str, entries: &[(&str, &[u8])]) -> Vec<u8> {
        let dir = test_dir(&format!("deps-zip-{name}"));
        let path = dir.join("a.zip");
        let owned: Vec<(String, Vec<u8>)> = entries
            .iter()
            .map(|(n, b)| (n.to_string(), b.to_vec()))
            .collect();
        crate::fsutil::zip_bytes(&owned, &path).unwrap();
        fs::read(path).unwrap()
    }

    fn manifest(archive: &[u8], dll: &[u8], lone: &[u8]) -> Manifest {
        let text = format!(
            r#"{{"schema":1,"items":[
              {{"id":"pkg","name":"Pkg","vendor":"V","version":"1.2","page":"https://github.com/v",
                "archive":{{"url":"https://github.com/v/pkg.zip","sha256":"{}","size":{}}},
                "files":[{{"to":"sub/a.dll","from":"bin/a.dll","version":"1.2.0.0","size":{},"sha256":"{}"}}]}},
              {{"id":"one","name":"One","vendor":"V","version":"3","page":"https://github.com/v",
                "files":[{{"to":"one.dll","url":"https://github.com/v/one.dll","size":{},"sha256":"{}"}}]}}
            ]}}"#,
            sha(archive),
            archive.len(),
            dll.len(),
            sha(dll),
            lone.len(),
            sha(lone)
        );
        Manifest::parse(&text).unwrap()
    }

    fn run(
        m: &Manifest,
        bin: &Path,
        mode: Mode,
        served: &[(&str, Vec<u8>)],
        cancel: bool,
    ) -> Vec<Outcome> {
        let checks = check_with(m, bin, bin, |_| None);
        let ids = plan(&checks, mode);
        let progress = Shared::default();
        let stop = AtomicBool::new(cancel);
        let fetch = |url: &str,
                     total: &mut dyn FnMut(u64),
                     sink: &mut dyn FnMut(&[u8]) -> Result<(), String>| {
            let body = served
                .iter()
                .find(|(u, _)| *u == url)
                .map(|(_, b)| b.clone())
                .ok_or("404")?;
            total(body.len() as u64);
            for piece in body.chunks(3) {
                sink(piece)?;
            }
            Ok(())
        };
        let install = |_: &Path, _: &[String]| Ok(0);
        Job {
            manifest: m,
            bin,
            mode,
            progress: &progress,
            cancel: &stop,
            fetch: &fetch,
            install: &install,
            stamp: "t".into(),
        }
        .run(&checks, &ids)
    }

    #[test]
    fn get_fetches_checks_and_places_only_what_is_needed() {
        let dll = b"pinned dll bytes".as_slice();
        let lone = b"lone".as_slice();
        let archive = zip_of(
            "get",
            &[("bin/a.dll", dll), ("bin/other.exe", b"not wanted")],
        );
        let m = manifest(&archive, dll, lone);
        let bin = test_dir("deps-get");
        let served = [
            ("https://github.com/v/pkg.zip", archive.clone()),
            ("https://github.com/v/one.dll", lone.to_vec()),
        ];
        let out = run(&m, &bin, Mode::Get, &served, false);
        assert!(out.iter().all(|o| o.result.is_ok()), "{out:?}");
        assert_eq!(fs::read(bin.join("sub").join("a.dll")).unwrap(), dll);
        assert_eq!(fs::read(bin.join("one.dll")).unwrap(), lone);
        assert!(!bin.join("bin").exists() && !bin.join("other.exe").exists());
        let after = check_with(&m, &bin, &bin, |_| None);
        assert!(after.iter().all(|c| c.state == State::Ok));
        // Nothing to do the second time.
        assert!(plan(&after, Mode::Get).is_empty() && plan(&after, Mode::Repair).is_empty());
    }

    #[test]
    fn a_tampered_download_is_refused_and_nothing_is_placed() {
        let dll = b"pinned dll bytes".as_slice();
        let archive = zip_of("bad", &[("bin/a.dll", dll)]);
        let m = manifest(&archive, dll, b"lone");
        let bin = test_dir("deps-bad");
        let mut evil = archive.clone();
        let last = evil.len() - 1;
        evil[last] ^= 1;
        let served = [
            ("https://github.com/v/pkg.zip", evil),
            ("https://github.com/v/one.dll", b"LONE".to_vec()),
        ];
        let out = run(&m, &bin, Mode::Get, &served, false);
        assert!(
            out.iter()
                .all(|o| o.result.as_ref().is_err_and(|e| e.contains("SHA-256"))),
            "{out:?}"
        );
        assert!(!bin.join("sub").join("a.dll").exists() && !bin.join("one.dll").exists());
    }

    #[test]
    fn get_keeps_a_newer_own_file_and_repair_puts_the_pinned_back() {
        let dll = b"pinned dll bytes".as_slice();
        let archive = zip_of("own", &[("bin/a.dll", dll)]);
        let m = manifest(&archive, dll, b"lone");
        let bin = test_dir("deps-own");
        fs::create_dir_all(bin.join("sub")).unwrap();
        fs::write(bin.join("sub").join("a.dll"), b"the player's newer one").unwrap();
        fs::write(bin.join("one.dll"), b"lone").unwrap();
        let newer = |_: &Path| Some([1, 3, 0, 0]);
        let checks = check_with(&m, &bin, &bin, newer);
        assert_eq!(checks[0].state, State::Present);
        assert!(plan(&checks, Mode::Get).is_empty());
        let older = |_: &Path| Some([1, 1, 0, 0]);
        assert_eq!(check_with(&m, &bin, &bin, older)[0].state, State::Outdated);
        let served = [("https://github.com/v/pkg.zip", archive.clone())];
        let out = run(&m, &bin, Mode::Repair, &served, false);
        assert!(out[0].result.is_ok(), "{out:?}");
        assert_eq!(fs::read(bin.join("sub").join("a.dll")).unwrap(), dll);
        assert_eq!(
            fs::read(bin.join(BACKUP).join("t").join("sub").join("a.dll")).unwrap(),
            b"the player's newer one"
        );
    }

    #[test]
    fn cancel_stops_before_anything_is_placed() {
        let dll = b"pinned dll bytes".as_slice();
        let archive = zip_of("cancel", &[("bin/a.dll", dll)]);
        let m = manifest(&archive, dll, b"lone");
        let bin = test_dir("deps-cancel");
        let out = run(&m, &bin, Mode::Get, &[], true);
        assert!(
            out.iter()
                .all(|o| o.result.as_ref().is_err_and(|e| e == CANCELLED))
        );
        assert!(!bin.join("sub").exists() && !bin.join("one.dll").exists());
    }

    #[test]
    fn a_failed_download_can_be_retried() {
        let dll = b"pinned dll bytes".as_slice();
        let archive = zip_of("retry", &[("bin/a.dll", dll)]);
        let m = manifest(&archive, dll, b"lone");
        let bin = test_dir("deps-retry");
        let out = run(&m, &bin, Mode::Get, &[], false);
        assert!(out.iter().all(|o| o.result.is_err()));
        let served = [
            ("https://github.com/v/pkg.zip", archive.clone()),
            ("https://github.com/v/one.dll", b"lone".to_vec()),
        ];
        let out = run(&m, &bin, Mode::Get, &served, false);
        assert!(out.iter().all(|o| o.result.is_ok()), "{out:?}");
    }

    #[test]
    fn the_offline_text_says_where_every_file_goes() {
        let m = Manifest::builtin().clone();
        let bin = PathBuf::from(r"X:\build\bin");
        let t = offline_text(&m, &[], &bin, true);
        for want in [
            "D3D12Core.dll",
            r"X:\build\bin\D3D12\D3D12Core.dll",
            r"X:\build\bin\fsr\amd_fidelityfx_upscaler_dx12.dll",
            r"X:\build\bin\xess\libxess_fg.dll",
            r"X:\build\bin\SDL3.dll",
            "https://api.nuget.org/",
            "bring your own",
        ] {
            assert!(t.contains(want), "{want}\n{t}");
        }
    }

    #[test]
    fn system_runtimes_count_by_version() {
        let m = Manifest::builtin().clone();
        let sys = test_dir("deps-sys");
        for f in ["vcruntime140.dll", "vcruntime140_1.dll", "msvcp140.dll"] {
            fs::write(sys.join(f), b"x").unwrap();
        }
        let bin = test_dir("deps-sys-bin");
        let new = check_with(&m, &bin, &sys, |_| Some([14, 52, 0, 0]));
        let vc = new.iter().find(|c| c.id == "vcredist").unwrap();
        assert_eq!(vc.state, State::Present);
        // Windows' own will do: neither press installs it.
        assert!(!plan(&new, Mode::Repair).contains(&"vcredist".to_string()));
        let old = check_with(&m, &bin, &sys, |_| Some([14, 29, 0, 0]));
        assert_eq!(
            old.iter().find(|c| c.id == "vcredist").unwrap().state,
            State::Outdated
        );
        assert!(plan(&old, Mode::Get).contains(&"vcredist".to_string()));
    }

    /// The real download path, once by hand (`cargo test -- --ignored
    /// winhttp`): SDL3's pinned archive from its vendor, checked and placed.
    #[test]
    #[ignore = "downloads from the vendor"]
    fn winhttp_gets_the_pinned_sdl() {
        let m = Manifest::builtin().clone();
        let bin = test_dir("deps-live");
        let checks = check(&m, &bin, Cards::default());
        let progress = Shared::default();
        let stop = AtomicBool::new(false);
        let install = |_: &Path, _: &[String]| Err("not in a test".to_string());
        let job = Job {
            manifest: &m,
            bin: &bin,
            mode: Mode::Get,
            progress: &progress,
            cancel: &stop,
            fetch: &winhttp_fetch,
            install: &install,
            stamp: "t".into(),
        };
        let out = job.run(&checks, &["sdl".to_string()]);
        assert!(out[0].result.is_ok(), "{out:?}");
        let after = check(&m, &bin, Cards::default());
        assert_eq!(
            after.iter().find(|c| c.id == "sdl").unwrap().state,
            State::Ok
        );
        assert!(progress.lock().unwrap().done > 1_000_000);
    }
}
