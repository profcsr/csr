//! "Start the game as": this program lies in a folder `native` beside the classic program, which starts it or the console's program, as the
//! menu's file says.
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

static CLASSIC: AtomicBool = AtomicBool::new(false);

pub(crate) fn choose(engine: &str) {
    CLASSIC.store(engine.eq_ignore_ascii_case("classic"), Relaxed);
}

/// What a restart starts: this program (`own`), or the classic program where the player wants the console's (where there is none, this
/// program goes on as itself).
pub(crate) fn program(own: PathBuf) -> PathBuf {
    let of = |own: &PathBuf| Some(own.parent()?.parent()?.join(merged_names::CLASSIC_PROGRAM)).filter(|classic| classic.is_file());
    if CLASSIC.load(Relaxed) { of(&own).unwrap_or(own) } else { own }
}
