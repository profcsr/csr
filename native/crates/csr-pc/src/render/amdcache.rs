//! Whether AMD's driver still has what the kept pipelines name (`LARP_AMD_DRIVER_CACHE_CHECK`, a port of larp's check, after larp-amd 4.7).
//!
//! What AMD's driver gives us to keep of a pipeline ([`super::compiled`]) carries no code: it is a key into the driver's own cache
//! (`%LOCALAPPDATA%\AMD\DxcCache`, kept by the name of the program's file, full at a few GiB, and emptied by a reset in its control panel). While
//! that has it, a pipeline is made from what was kept in about a millisecond; once it was emptied or other games pushed ours out, each is compiled
//! anew, and a draw waits a fifth of a second or seconds for it (it waits: gate G1). What [`super::prepare`] knows of Windows' file says nothing of it.
//!
//! So the first [`SAMPLE`] pipelines a start makes from disk are timed. If 4 of them, and 2 in 100, took [`LOST_FROM`] or more, the driver's cache
//! is taken as lost; one line says the verdict and the sample's times either way. Lost, what says that everything is finished for this place goes
//! (`ready-*.bin`, `finished-*.bin`), so that the next start makes all again before play ([`super::prepare`]), from what was kept, which fills the
//! driver's cache anew. `log`: the verdict only, `0`/`off`: no sample. Only on AMD's cards, and only while the game plays.
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

/// So many made from disk are the sample.
pub(super) const SAMPLE: usize = 128;
/// Made from disk in so long or longer: compiled anew, the driver did not have it.
pub(super) const LOST_FROM: Duration = Duration::from_millis(50);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Check {
    Off,
    Log,
    /// The verdict, and lost: the next start makes all again.
    Again,
}

/// `LARP_AMD_DRIVER_CACHE_CHECK` (trimmed, any case): `0`/`off` off, `log` the verdict only, anything else (or nothing) the check with its
/// consequence.
pub(super) fn asked(value: Option<&str>) -> Check {
    match value.map(|v| v.trim().to_ascii_lowercase()).as_deref() {
        Some("0" | "off" | "false" | "no") => Check::Off,
        Some("log") => Check::Log,
        _ => Check::Again,
    }
}

static ARMED: AtomicBool = AtomicBool::new(false);
static CHECK: Mutex<Option<Check>> = Mutex::new(None);
/// Tenths of a millisecond each took.
static TIMES: Mutex<Vec<u32>> = Mutex::new(Vec::new());

/// The game plays on `amd`'s card: from now on what is made from disk is timed, until there is a verdict.
pub(super) fn arm(amd: bool) {
    if !amd {
        return;
    }
    let check = asked(std::env::var("LARP_AMD_DRIVER_CACHE_CHECK").ok().as_deref());
    *CHECK.lock().unwrap_or_else(PoisonError::into_inner) = Some(check);
    ARMED.store(check != Check::Off, Ordering::Release);
}

/// A pipeline was made from what was kept, in `took`. (Cheap when there is no sample to take.)
pub(super) fn made_from_disk(took: Duration) {
    if !ARMED.load(Ordering::Acquire) {
        return;
    }
    let full = {
        let mut times = TIMES.lock().unwrap_or_else(PoisonError::into_inner);
        if times.len() >= SAMPLE {
            return;
        }
        times.push((took.as_micros() / 100).min(u128::from(u32::MAX)) as u32);
        (times.len() == SAMPLE).then(|| std::mem::take(&mut *times))
    };
    if let Some(times) = full {
        ARMED.store(false, Ordering::Release);
        let check = CHECK.lock().unwrap_or_else(PoisonError::into_inner).unwrap_or(Check::Off);
        judge(times, check);
    }
}

/// How many of `tenths` were lost, and whether that is enough: 4 at least, and 2 in 100.
pub(super) fn says_lost(tenths: &[u32]) -> (usize, bool) {
    let from = (LOST_FROM.as_micros() / 100) as u32;
    let lost = tenths.iter().filter(|&&t| t >= from).count();
    (lost, lost >= 4 && lost * 50 >= tenths.len())
}

fn judge(mut tenths: Vec<u32>, check: Check) {
    tenths.sort_unstable();
    let (lost, is_lost) = says_lost(&tenths);
    let ms = |at: usize| tenths.get(at).map_or(0.0, |&t| f64::from(t) / 10.0);
    let n = tenths.len();
    let line = format!(
        "{n} made from disk: {lost} took 50 ms or longer; median {:.1} ms, 90 % {:.1} ms, longest {:.1} ms",
        ms(n / 2),
        ms(n * 9 / 10),
        ms(n.saturating_sub(1))
    );
    if !is_lost {
        tracing::info!("PC renderer: AMD driver cache check: the driver has what the kept pipelines name ({line}) (LARP_AMD_DRIVER_CACHE_CHECK)");
        return;
    }
    let again = check == Check::Again && super::compiled::open_folder().is_some_and(|folder| finished_no_longer(folder) > 0);
    tracing::warn!(
        "PC renderer: AMD driver cache check: the driver's own cache no longer has what the kept pipelines name ({line}); draws wait for them to be \
         compiled anew. {} (LARP_AMD_DRIVER_CACHE_CHECK=log: the verdict only)",
        if again { "The next start compiles everything again before play" } else { "Nothing else is done about it" }
    );
}

/// Removes what says that everything is finished in `folder`: how many files went.
fn finished_no_longer(folder: &Path) -> usize {
    let ours = |name: &str| (name.starts_with("ready-") || name.starts_with("finished-")) && name.ends_with(".bin");
    let Ok(all) = std::fs::read_dir(folder) else { return 0 };
    all.flatten().filter(|f| f.file_name().to_str().is_some_and(ours)).filter(|f| std::fs::remove_file(f.path()).is_ok()).count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_switch_reads_off_log_and_on() {
        assert_eq!(asked(None), Check::Again);
        assert_eq!(asked(Some("1")), Check::Again);
        assert_eq!(asked(Some(" LOG ")), Check::Log);
        assert_eq!(asked(Some("off")), Check::Off);
        assert_eq!(asked(Some("0")), Check::Off);
    }

    #[test]
    fn the_sample_says_lost_from_4_and_2_in_100() {
        let slow = (LOST_FROM.as_micros() / 100) as u32;
        let mut t = vec![12u32; 196];
        t.extend([slow; 4]);
        assert_eq!(says_lost(&t), (4, true));
        t.push(12);
        assert_eq!(says_lost(&t), (4, false));
        let mut few = vec![12u32; 6];
        few.extend([slow; 3]);
        assert_eq!(says_lost(&few), (3, false));
        assert_eq!(says_lost(&[slow - 1; 8]), (0, false));
        assert_eq!(says_lost(&[]), (0, false));
        let mut sample = vec![10u32; SAMPLE - 4];
        sample.extend([slow * 10; 4]);
        assert_eq!(says_lost(&sample), (4, true));
    }

    #[test]
    fn a_lost_cache_takes_away_what_says_everything_is_finished_and_nothing_else() {
        let at = crate::render::compiled::tests::folder("amdcache");
        std::fs::create_dir_all(&at).unwrap();
        let ours = ["ready-00ab.bin", "finished-5b2c.bin", "finished-77.bin"];
        let others = ["pipelines.bin", "pipelines.list", "created-pipelines.bin", "ready.txt", "own.pipelines"];
        for f in ours.iter().chain(&others) {
            std::fs::write(at.join(f), [1]).unwrap();
        }
        assert_eq!(finished_no_longer(&at), 3);
        assert!(ours.iter().all(|f| !at.join(f).exists()) && others.iter().all(|f| at.join(f).exists()));
        let _ = std::fs::remove_dir_all(&at);
    }
}
