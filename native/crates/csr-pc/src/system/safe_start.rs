//! The safe-start note and device-removed data for the start after a loss (from larpcity/larp builds 150 and 151; the idea from
//! victory-bogdy's engine 3.1.1).
//!
//! The note is a small file a launcher reads to offer a safer start after a run that lost the card's device or stood still with no frames.
//! The program only writes it and takes it away; it never changes its own switches because of it. It lives in the logs' folder (that of
//! `HUSTLER_LOG_FILE`; else `<package>\logs` when the program is in a folder named `bin`; else beside the program) as `safe-start.note`, two
//! plain `key=value` lines (a reader leaves out keys it does not know):
//!
//! ```text
//! reason=device-lost
//! when=2026-12-24T13:05:09Z
//! ```
//!
//! `reason` is `device-lost` or `no-frames`; `when` the time in UTC. A run that lost nothing, drew frames and ends in good order takes the
//! note away; a launcher does when the player takes or turns down its offer.
//!
//! After a loss the next start keeps device-removed data (DRED: breadcrumbs and page faults) so that its report says where the card was,
//! though `HUSTLER_D3D12_DRED` is not set: the marker `gpu-lost.marker` beside the note holds two starts after a run that had no such data,
//! one after a run that had it. `LARP_DRED_AFTER_HANG=0` turns that off. Always-on DRED costs CPU time, so it is not on otherwise.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

/// The note's file name.
pub(crate) const NOTE: &str = "safe-start.note";
/// The marker's.
const MARKER: &str = "gpu-lost.marker";
const MARKER_ONCE: &str = "the card's device was lost in the last run; the next start keeps device-removed data\n";
const MARKER_TWICE: &str = "the card's device was lost in the last run with no device-removed data; the next two starts keep it\n";

/// This run lost the device, or stood still.
static LOST: AtomicBool = AtomicBool::new(false);
static STOOD_STILL: AtomicBool = AtomicBool::new(false);

/// The note's text.
fn note(reason: &str, secs: u64) -> String {
    format!("reason={reason}\nwhen={}\n", iso_utc(secs))
}

/// `secs` since 1970 as `YYYY-MM-DDTHH:MM:SSZ`.
fn iso_utc(secs: u64) -> String {
    let (days, rest) = ((secs / 86_400) as i64, secs % 86_400);
    // The civil date of a day since 1970-01-01 (Howard Hinnant's way).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z", rest / 3600, rest % 3600 / 60, rest % 60)
}

/// The folder of the note, as the module's header says.
fn folder_of(log: Option<&Path>, exe: &Path) -> Option<PathBuf> {
    if let Some(folder) = log.and_then(Path::parent).filter(|f| !f.as_os_str().is_empty()) {
        return Some(folder.to_path_buf());
    }
    let folder = exe.parent()?;
    let in_bin = folder.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.eq_ignore_ascii_case("bin"));
    Some(if in_bin { folder.parent()?.join("logs") } else { folder.to_path_buf() })
}

fn folder() -> Option<PathBuf> {
    static FOLDER: OnceLock<Option<PathBuf>> = OnceLock::new();
    FOLDER
        .get_or_init(|| {
            let log = std::env::var_os("HUSTLER_LOG_FILE").map(PathBuf::from);
            folder_of(log.as_deref(), &std::env::current_exe().ok()?)
        })
        .clone()
}

fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

fn write(path: &Path, text: &str) {
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Err(e) = std::fs::write(path, text) {
        tracing::warn!("{} is not written: {e}", path.display());
    }
}

/// The run lost the card's device. (The program ends now.)
pub(crate) fn lost() {
    LOST.store(true, Relaxed);
    let Some(folder) = folder() else { return };
    write(&folder.join(NOTE), &note("device-lost", now()));
    if after_hang_wanted() {
        write(&folder.join(MARKER), if dred_this_run() { MARKER_ONCE } else { MARKER_TWICE });
    }
}

/// The game stood still with no frames and ends itself.
pub(crate) fn stood_still() {
    if LOST.load(Relaxed) || STOOD_STILL.swap(true, Relaxed) {
        return;
    }
    if let Some(folder) = folder() {
        write(&folder.join(NOTE), &note("no-frames", now()));
    }
}

/// Whether a run ending now ends in good order: nothing lost, no standstill, and frames drawn.
fn clean(lost: bool, stood_still: bool, frames: u64) -> bool {
    !lost && !stood_still && frames > 0
}

/// The game ends in good order: an old note goes.
pub(crate) fn ends() {
    if clean(LOST.load(Relaxed), STOOD_STILL.load(Relaxed), crate::render::frames::now())
        && let Some(folder) = folder()
    {
        let _ = std::fs::remove_file(folder.join(NOTE));
    }
}

/// `LARP_DRED_AFTER_HANG`: on unless `0`.
fn after_hang_wanted() -> bool {
    !matches!(std::env::var("LARP_DRED_AFTER_HANG").as_deref().map(str::trim), Ok("0" | "off" | "false" | "no"))
}

/// Whether `HUSTLER_D3D12_DRED` asks for device-removed data (`0` and the other off words do not).
pub(crate) fn dred_asked() -> Option<std::ffi::OsString> {
    std::env::var_os("HUSTLER_D3D12_DRED").filter(|v| !matches!(v.to_string_lossy().trim().to_ascii_lowercase().as_str(), "" | "0" | "off" | "false" | "no"))
}

/// Whether this run keeps device-removed data, asked for or after a loss.
fn dred_this_run() -> bool {
    dred_asked().is_some() || AFTER_LOSS.get().copied().unwrap_or(false)
}

static AFTER_LOSS: OnceLock<bool> = OnceLock::new();

/// Whether this start keeps device-removed data because the last one lost the device (asked once, before the device is made).
pub(crate) fn dred_after_loss() -> bool {
    *AFTER_LOSS.get_or_init(|| {
        // (A run that only compiles leaves the marker to the play after it.)
        if !after_hang_wanted() || std::env::var_os("HUSTLER_PC_RENDER_COMPILE").is_some_and(|v| !v.is_empty() && v != "0") {
            return false;
        }
        let Some(marker) = folder().map(|f| f.join(MARKER)) else { return false };
        let taken = take_marker(&marker);
        if taken {
            tracing::warn!(
                "the last run lost the card's device: device-removed data (breadcrumbs, page faults) is kept in this one \
                 (LARP_DRED_AFTER_HANG=0 turns this off)"
            );
        }
        taken
    })
}

/// Whether the marker at `path` has this start keep device-removed data. One for two starts is cut to one; any other is taken away.
fn take_marker(path: &Path) -> bool {
    let Ok(text) = std::fs::read(path) else { return false };
    if text == MARKER_TWICE.as_bytes() && std::fs::write(path, MARKER_ONCE).is_ok() {
        return true;
    }
    let _ = std::fs::remove_file(path);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_note_is_two_lines_with_the_time_in_utc() {
        assert_eq!(note("device-lost", 1_766_581_509), "reason=device-lost\nwhen=2025-12-24T13:05:09Z\n");
        assert_eq!(iso_utc(0), "1970-01-01T00:00:00Z");
        assert_eq!(iso_utc(951_782_400), "2000-02-29T00:00:00Z");
        assert_eq!(iso_utc(1_798_761_599), "2026-12-31T23:59:59Z");
    }

    #[test]
    fn the_note_goes_with_the_logs() {
        let exe = Path::new(r"C:\csr\bin\csr.exe");
        assert_eq!(folder_of(None, exe), Some(PathBuf::from(r"C:\csr\logs")));
        assert_eq!(folder_of(Some(Path::new(r"D:\l\play.log")), exe), Some(PathBuf::from(r"D:\l")));
        assert_eq!(folder_of(None, Path::new(r"C:\x\csr.exe")), Some(PathBuf::from(r"C:\x")));
    }

    #[test]
    fn only_a_run_without_loss_or_standstill_that_drew_frames_ends_in_good_order() {
        assert!(clean(false, false, 10));
        assert!(!clean(true, false, 10) && !clean(false, true, 10) && !clean(false, false, 0));
    }

    #[test]
    fn the_marker_holds_one_or_two_starts() {
        let dir = std::env::temp_dir().join(format!("csr-gpu-lost-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(MARKER);
        assert!(!take_marker(&path), "no marker");
        std::fs::write(&path, MARKER_TWICE).unwrap();
        assert!(take_marker(&path) && take_marker(&path), "two starts");
        assert!(!take_marker(&path), "then none");
        std::fs::write(&path, MARKER_ONCE).unwrap();
        assert!(take_marker(&path) && !take_marker(&path), "one start");
        let _ = std::fs::remove_dir_all(dir);
    }
}
