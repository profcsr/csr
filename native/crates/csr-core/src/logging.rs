//! One tracing setup for every binary.
//!
//! Filter with `HUSTLER_LOG` (falls back to `RUST_LOG`), e.g.
//! `HUSTLER_LOG=csr_loader=trace,info`. A plain release build logs info
//! and above whatever the filter asks for; a build with the `diagnostics`
//! feature can log every level and by default logs the layer's own debug
//! lines too. Set `HUSTLER_LOG_FILE` to an absolute path to mirror the same
//! events to a plain-text file, replacing the previous run's log (csr: which is kept first, see
//! [`keep_older`]).
//!
//! # Levels
//!
//! - `error`: something failed and has consequences the layer cannot
//!   cover (the device is removed, a call with no fallback fails).
//! - `warn`: something went wrong or is not supported and the layer fell
//!   back in a way that may show (a feature refused, a file missing, a view
//!   left null). Once per kind, with a count if it repeats; never for an
//!   expected event.
//! - `info`, what a release build shows: what is running (build, console,
//!   title, device, the settings and switches in effect, the upscaler),
//!   milestones (the world is running, the title exited), and the periodic
//!   frame line with the presents' timing. A few dozen lines at the start,
//!   then a few lines each report.
//! - `debug`, what a diagnostics build shows: the periodic reports of
//!   counters, once-per-kind notes, the debugging switches' states, and
//!   events that come at most a few hundred times a run.
//! - `trace`: one line per object, call or frame beyond that; shown only
//!   when `HUSTLER_LOG` asks for it.
//!
//! # Form
//!
//! - A message starts with its subject and a colon (`copy queue: ...`,
//!   `pipelines: ...`): the thing it is about, in plain words, not the
//!   module, which the target already names.
//! - Then what happened, in plain words. A report says what it counts and
//!   over what (`per frame`, `since the last line`).
//! - Every number has a label and a unit (`sent 12.3 MB/frame`,
//!   `waited 0.4 ms`); identifiers are fields (`hash=...`).
//! - No history and no commentary: no "as before", run names, or why the
//!   code is as it is. That is for comments.
//! - A count that shows a wrong premise when it is not 0 says `expected 0`.
//! - A long report continues on lines indented two spaces; no line much
//!   past 200 characters.

use std::fs::File;
use std::path::Path;

use tracing_subscriber::EnvFilter;
use tracing_subscriber::filter::LevelFilter;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;

use crate::log_behind::Behind;
pub use crate::log_behind::{go as write_behind, stop as write_at_once, written};

/// The most verbose level this build can log.
const CAP: LevelFilter = if cfg!(feature = "diagnostics") {
    LevelFilter::TRACE
} else {
    LevelFilter::INFO
};

/// The filter without `HUSTLER_LOG`: info, and in a diagnostics build the
/// debug lines of the layer's own crates (every target starting `csr`).
const DEFAULT: &str = if cfg!(feature = "diagnostics") {
    "info,csr=debug"
} else {
    "info"
};

pub fn init() {
    let filter = std::env::var("HUSTLER_LOG")
        .or_else(|_| std::env::var("RUST_LOG"))
        .ok()
        .and_then(|v| EnvFilter::try_new(v).ok())
        .unwrap_or_else(|| EnvFilter::new(DEFAULT));
    let path = std::env::var_os("HUSTLER_LOG_FILE");
    let _ = subscriber(filter, path.as_deref().map(Path::new)).try_init();
}

fn open_log(path: &Path) -> anyhow::Result<File> {
    anyhow::ensure!(path.is_absolute(), "expected an absolute log path");
    crate::ensure_outside_repo(path)?;
    // csr: the log of the start before is kept once per process: the program and its library both open the log, and the second
    // must not move the file the first is writing (`LARP_LOG_KEPT` holds the process's id once it is done).
    let id = std::process::id().to_string();
    if std::env::var("LARP_LOG_KEPT").ok().as_deref() != Some(id.as_str()) {
        keep_older(path, kept_logs(std::env::var("LARP_LOG_KEEP").ok().as_deref()));
        // SAFETY: set while the log is being opened, before any other thread of ours reads the environment.
        unsafe { std::env::set_var("LARP_LOG_KEPT", &id) };
    }
    Ok(File::create(path)?)
}

/// csr: how many logs of earlier starts are kept (`LARP_LOG_KEEP`, 30; 0: the log of the start before is replaced, as without it).
fn kept_logs(value: Option<&str>) -> usize {
    value.and_then(|v| v.trim().parse().ok()).unwrap_or(30).min(1000)
}

/// csr: the log of the start before, moved into `<name>-older` beside it under the time it was last written (`<name> 2026-12-25 14-03-07.log`,
/// UTC), and of those only the newest `keep` kept. Nothing is kept with 0; a failure only costs the old log. From Hustler AMD beta-3
/// (its start script keeps the last 30 starts' logs), written anew; GPL-3.0.
fn keep_older(path: &Path, keep: usize) {
    if keep == 0 {
        return;
    }
    let Some(meta) = std::fs::metadata(path).ok().filter(std::fs::Metadata::is_file) else { return };
    let (Some(stem), Some(folder)) = (path.file_stem().map(|s| s.to_string_lossy().into_owned()), path.parent()) else { return };
    let extension = path.extension().map_or(String::new(), |e| format!(".{}", e.to_string_lossy()));
    let older = folder.join(format!("{stem}-older"));
    // Its last write, not its creation: Windows gives a file made again under the same name within seconds the old one's creation time.
    let began = meta.modified().or_else(|_| meta.created()).ok();
    let stamp = began.and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or_else(|| "unknown".to_owned(), |d| stamp(d.as_secs()));
    if std::fs::create_dir_all(&older).is_err() {
        return;
    }
    let mut to = older.join(format!("{stem} {stamp}{extension}"));
    for n in 2.. {
        if !to.exists() {
            break;
        }
        to = older.join(format!("{stem} {stamp} ({n}){extension}"));
    }
    if std::fs::rename(path, &to).is_err() {
        return;
    }
    // The newest `keep` by name: the stamps sort by time.
    let mut all: Vec<_> = std::fs::read_dir(&older)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with(&format!("{stem} "))))
        .collect();
    all.sort();
    for gone in all.iter().take(all.len().saturating_sub(keep)) {
        let _ = std::fs::remove_file(gone);
    }
}

/// csr: `seconds` since 1970 as `2026-12-25 14-03-07` (UTC; a name for a file).
fn stamp(seconds: u64) -> String {
    let (days, rest) = (seconds / 86_400, seconds % 86_400);
    // Days to a civil date (Howard Hinnant's algorithm).
    let z = days as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02} {:02}-{:02}-{:02}", rest / 3_600, rest / 60 % 60, rest % 60)
}

fn subscriber(filter: EnvFilter, path: Option<&Path>) -> impl tracing::Subscriber + Send + Sync {
    // Proton can lose stderr. Keep both outputs under the same level and target filters.
    let file_layer =
        path.filter(|path| !path.as_os_str().is_empty())
            .and_then(|path| match open_log(path) {
                Ok(file) => Some(
                    tracing_subscriber::fmt::layer()
                        .with_ansi(false)
                        .with_writer(Behind::new(file)),
                ),
                Err(error) => {
                    eprintln!("logging: cannot open {path:?}: {error}, continuing with stderr");
                    None
                }
            });
    tracing_subscriber::registry()
        .with(CAP)
        .with(filter)
        .with(
            tracing_subscriber::fmt::layer()
                .with_target(true)
                .with_writer(Behind::new(std::io::stderr())),
        )
        .with(file_layer)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Scratch;
    use std::fs;

    #[test]
    fn log_mirrors_filtered_events_as_plain_text_for_the_current_run() {
        let dir = Scratch::new("log");
        let path = dir.0.join("last run.log");
        fs::write(&path, "previous run").unwrap();
        let sub = subscriber(EnvFilter::new("warn"), Some(&path));
        tracing::subscriber::with_default(sub, || {
            tracing::info!("filtered out");
            tracing::warn!("current run");
        });
        let log = fs::read_to_string(&path).unwrap();
        assert!(log.contains("current run"));
        assert!(!log.contains("previous run"));
        assert!(!log.contains("filtered out"));
        assert!(!log.contains('\x1b'));
    }

    #[test]
    fn the_logs_of_earlier_starts_are_kept_newest_first_and_only_so_many() {
        assert_eq!(stamp(0), "1970-01-01 00-00-00");
        assert_eq!(stamp(1_766_671_387), "2025-12-25 14-03-07");
        assert_eq!((kept_logs(None), kept_logs(Some(" 5 ")), kept_logs(Some("0")), kept_logs(Some("x"))), (30, 5, 0, 30));
        let dir = Scratch::new("log-keep");
        let path = dir.0.join("csr.log");
        let older = dir.0.join("csr-older");
        for run in 0..4 {
            fs::write(&path, format!("run {run}")).unwrap();
            keep_older(&path, 2);
            assert!(!path.exists());
        }
        let kept: Vec<_> = fs::read_dir(&older).unwrap().flatten().map(|e| fs::read_to_string(e.path()).unwrap()).collect();
        assert_eq!(kept.len(), 2, "{kept:?}");
        // With 0 the log is left to be replaced.
        fs::write(&path, "last").unwrap();
        keep_older(&path, 0);
        assert!(path.exists());
    }

    #[test]
    fn disabled_or_unavailable_log_keeps_stderr_enabled() {
        let dir = Scratch::new("log-fallback");
        let path = dir.0.join("last-run.log");
        fs::write(&path, "keep").unwrap();
        for dest in [None, Some(Path::new("")), Some(dir.0.as_path())] {
            let sub = subscriber(EnvFilter::new("info"), dest);
            tracing::subscriber::with_default(sub, || {
                assert!(tracing::enabled!(tracing::Level::INFO))
            });
        }
        fs::write(dir.0.join(crate::policy::ROOT_MARKER), "").unwrap();
        assert!(open_log(&path).is_err());
        assert_eq!(fs::read_to_string(path).unwrap(), "keep");
    }
}
