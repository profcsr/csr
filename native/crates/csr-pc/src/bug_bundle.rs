//! The bug bundle's key, Ctrl+F12: the logs and settings in one zip for a report (`crate::player::zip_logs`, the player's name left out of
//! paths), made here and never sent anywhere. One at a time, at most one every 10 seconds; Ctrl+F12 takes no screenshot.
//! `LARP_BUG_BUNDLE=0` turns the key off. From larpcity/larp (`bugreport.rs`, after larp-more-better's bug bundle, GPL-3.0-or-later).

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::time::{SystemTime, UNIX_EPOCH};

use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_CONTROL, VK_F12};

const COOLDOWN_S: u64 = 10;

static BUSY: AtomicBool = AtomicBool::new(false);
static LAST_S: AtomicU64 = AtomicU64::new(0);

fn now_s() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// Whether the key is on (read once).
fn on() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| !matches!(std::env::var("LARP_BUG_BUNDLE").as_deref().map(str::trim), Ok("0" | "off" | "false" | "no")))
}

/// Whether a press at `now` makes one: none under way, and the last over [`COOLDOWN_S`] ago.
fn admitted(busy: bool, last: u64, now: u64) -> bool {
    !busy && (last == 0 || now.saturating_sub(last) >= COOLDOWN_S)
}

/// Whether this key-down is Ctrl+F12, the bundle's key.
pub(crate) fn is_key(vk: usize) -> bool {
    // SAFETY: a plain question about this thread's keyboard.
    on() && vk == usize::from(VK_F12) && unsafe { GetKeyState(i32::from(VK_CONTROL)) } < 0
}

/// Makes one on a thread of its own, and says where it is.
pub(crate) fn take() {
    let now = now_s();
    if !admitted(BUSY.load(Relaxed), LAST_S.load(Relaxed), now) || BUSY.swap(true, Relaxed) {
        crate::panels::brief("Bug bundle: one is being made, or was just made");
        return;
    }
    LAST_S.store(now, Relaxed);
    crate::panels::brief("Bug bundle: zipping the logs");
    let work = || {
        match crate::player::zip_logs() {
            Ok(path) => {
                tracing::info!("bug bundle: {}", path.display());
                crate::panels::notice("Bug bundle", path.display().to_string());
            }
            Err(e) => {
                tracing::warn!("bug bundle: not made: {e}");
                crate::panels::notice("Bug bundle", format!("not made: {e}"));
            }
        }
        BUSY.store(false, Relaxed);
    };
    if let Err(e) = std::thread::Builder::new().name("pc-bug-bundle".into()).spawn(work) {
        tracing::warn!("bug bundle: {e}");
        BUSY.store(false, Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::admitted;

    #[test]
    fn one_at_a_time_and_not_within_ten_seconds_of_the_last() {
        assert!(admitted(false, 0, 100));
        assert!(!admitted(true, 0, 100), "one under way");
        assert!(!admitted(false, 95, 100), "five seconds after the last");
        assert!(admitted(false, 90, 100), "ten after it");
    }
}
