//! The achievement toast (`LARP_ACH_TOAST`, off: upstream's notice shows instead): an unlock queues a short card that csr's overlay shows at
//! the top of the picture for [`HOLD`], one after another, whatever the F9 panel is doing.
//!
//! Here is the queue and its timing; the overlay draws the [`front`] in its own style. Hooked by one line in `csr-pc` `achievements.rs`
//! where upstream tells of an unlock. Ported from larp (`larp-gpu` `overlay/achievements.rs`, whose queue and timing are from mothercore
//! 6779e297af, GPL-3.0).
use std::collections::VecDeque;
use std::sync::Mutex;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

/// How long one toast shows, from the moment it comes to the front of the queue.
pub const HOLD: Duration = Duration::from_millis(4000);
/// The most toasts waiting; an older one gives way.
const WAITING: usize = 16;

/// An unlock: the achievement's number, its name and its line (as upstream's notice words them), and since when it shows (None: waiting).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Toast {
    pub id: u32,
    pub name: String,
    pub line: String,
    pub shown: Option<Instant>,
}

static TOASTS: Mutex<VecDeque<Toast>> = Mutex::new(VecDeque::new());

/// Whether csr's toast is asked for (`LARP_ACH_TOAST=1`), read once.
pub fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let on = csr_core::switch::on("LARP_ACH_TOAST");
        if on {
            tracing::info!("achievements: unlocks show as csr's toast (LARP_ACH_TOAST=1)");
        }
        on
    })
}

/// An achievement unlocked. True: queued for csr's toast, the caller shows nothing; false (the switch off): the caller tells of it its way.
pub fn unlocked(id: u32, name: String, line: String) -> bool {
    on() && {
        queue(&TOASTS, Toast { id, name, line, shown: None });
        true
    }
}

fn queue(toasts: &Mutex<VecDeque<Toast>>, toast: Toast) {
    let mut held = toasts.lock().unwrap_or_else(|e| e.into_inner());
    if held.len() >= WAITING {
        held.pop_front();
    }
    held.push_back(toast);
}

/// The toast to show at `now`, if any: the front of the queue, shown for [`HOLD`] from when it first came here, then the next.
pub fn front(now: Instant) -> Option<Toast> {
    front_of(&TOASTS, now)
}

fn front_of(toasts: &Mutex<VecDeque<Toast>>, now: Instant) -> Option<Toast> {
    let mut held = toasts.lock().unwrap_or_else(|e| e.into_inner());
    while let Some(first) = held.front_mut() {
        match first.shown {
            None => {
                first.shown = Some(now);
                return Some(first.clone());
            }
            Some(at) if now.duration_since(at) < HOLD => return Some(first.clone()),
            Some(_) => {
                held.pop_front();
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn toast(id: u32) -> Toast {
        Toast { id, name: format!("n{id}"), line: String::new(), shown: None }
    }

    #[test]
    fn toasts_show_in_order_each_for_its_hold() {
        let q = Mutex::new(VecDeque::new());
        queue(&q, toast(1));
        queue(&q, toast(2));
        let t0 = Instant::now();
        assert_eq!(front_of(&q, t0).map(|t| t.id), Some(1));
        assert_eq!(front_of(&q, t0 + HOLD / 2).map(|t| t.id), Some(1));
        assert_eq!(front_of(&q, t0 + HOLD).map(|t| t.id), Some(2));
        assert_eq!(front_of(&q, t0 + HOLD * 2 + Duration::from_millis(1)), None);
    }

    #[test]
    fn an_old_toast_gives_way_when_too_many_wait() {
        let q = Mutex::new(VecDeque::new());
        for id in 0..WAITING as u32 + 2 {
            queue(&q, toast(id));
        }
        assert_eq!(front_of(&q, Instant::now()).map(|t| t.id), Some(2));
    }
}
