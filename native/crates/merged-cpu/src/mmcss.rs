//! `LARP_MMCSS_GAMES=1` (off unless an on word; a launcher option for an A/B): each of the renderer's frame threads (the threads that hand
//! the lists and the pictures over, the generated pictures' thread, the XeSS frame generation pacer) joins the Multimedia Class Scheduler's
//! "Games" task at critical priority (`AvSetMmThreadCharacteristicsW("Games")`, `AvSetMmThreadPriority(AVRT_PRIORITY_CRITICAL)`). Where
//! Windows refuses, the thread keeps the priority it set itself.
//!
//! Scheduling only: the same work and the same picture. No gain was measured by its sources (mother's launcher says it gave none). MMCSS
//! lifts a thread into the real-time range for most of each period: on a CPU with few cores the frame threads then starve the engine's own
//! threads and the driver's (vodka f66e98a0e5 moved its relay off MMCSS for it on 6-core CPUs). Hence off, and a warning in the log below
//! 16 logical processors.
//!
//! Ported from larp (`crates/larp-hle/src/modules/mmcss.rs`), there from Dagorhir (`dpc_shield.rs` `register_mmcss_games`) and mother (its
//! launcher's `mmcss` switch); GPL-3.0-or-later. Hooked by one line at each frame thread's own priority (`csr-pc` `render/`).
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

/// The least logical processors the option is meant for (8 cores with two threads each).
const MEANT_FOR: usize = 16;

/// Whether `LARP_MMCSS_GAMES` asks for it ([`csr_core::switch::on`]); read and logged once, with a warning on a CPU of fewer than
/// [`MEANT_FOR`] logical processors.
pub fn asked() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let on = csr_core::switch::on("LARP_MMCSS_GAMES");
        if on {
            let logical = std::thread::available_parallelism().map_or(0, |n| n.get());
            tracing::info!("thread scheduling: the renderer's frame threads join MMCSS \"Games\" at critical priority (LARP_MMCSS_GAMES)");
            if !meant_for(logical) {
                tracing::warn!(
                    logical_processors = logical,
                    "LARP_MMCSS_GAMES is for CPUs of 8 cores or more (16 logical processors): on fewer, real-time frame threads can starve the \
                     engine's threads and the driver's (worse pacing); compare with it off"
                );
            }
        }
        on
    })
}

/// Whether a CPU of `logical` processors is one the option is meant for.
fn meant_for(logical: usize) -> bool {
    logical >= MEANT_FOR
}

/// Frame threads that joined "Games", and those Windows refused.
static JOINED: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];

/// UTF-16 "Games", NUL-terminated.
const GAMES: [u16; 6] = [b'G' as u16, b'a' as u16, b'm' as u16, b'e' as u16, b's' as u16, 0];

/// The calling thread, one of the renderer's frame threads, joins "Games" at critical priority when [`asked`]; nothing otherwise.
pub fn join_current_thread() {
    use windows_sys::Win32::System::Threading::{AVRT_PRIORITY_CRITICAL, AvSetMmThreadCharacteristicsW, AvSetMmThreadPriority};
    if !asked() {
        return;
    }
    let mut index = 0u32;
    // SAFETY: a NUL-terminated task name and room for its index.
    let handle = unsafe { AvSetMmThreadCharacteristicsW(GAMES.as_ptr(), &mut index) };
    let joined = !handle.is_null();
    if joined {
        // SAFETY: the handle Windows just gave this thread.
        unsafe { AvSetMmThreadPriority(handle, AVRT_PRIORITY_CRITICAL) };
    }
    if JOINED[usize::from(!joined)].fetch_add(1, Relaxed) == 0 {
        if joined {
            tracing::info!("thread scheduling: the first frame thread joined MMCSS \"Games\" (LARP_MMCSS_GAMES)");
        } else {
            tracing::warn!(error = %std::io::Error::last_os_error(), "thread scheduling: Windows would not let a frame thread join MMCSS \"Games\"; it keeps its own priority");
        }
    }
}

// ---- `LARP_AUDIO_MMCSS=1` (off): the sound's decoding threads join MMCSS "Pro Audio" -------------------------------------------------------
//
// csr-sound's decoding threads (XMA, Opus, reverb) already run at the mixer's time-critical priority; with this they also join the
// Multimedia Class Scheduler's "Pro Audio" task, which keeps them scheduled on a busy CPU (crackle on CPU-bound PCs, vodka #365). Where
// Windows refuses, a line says how to check the MMCSS service. Scheduling only: the same sound. From vodka v0.9.2 d0a599489c (#5286,
// JoshTheGameDev, its `LARP_AUDIO_MMCSS`), GPL-3.0-or-later.

/// UTF-16 "Pro Audio", NUL-terminated.
const PRO_AUDIO: [u16; 10] = [b'P' as u16, b'r' as u16, b'o' as u16, b' ' as u16, b'A' as u16, b'u' as u16, b'd' as u16, b'i' as u16, b'o' as u16, 0];

/// Whether `LARP_AUDIO_MMCSS` asks for it; read once.
fn audio_asked() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| csr_core::switch::on("LARP_AUDIO_MMCSS"))
}

/// The calling thread, one of the sound's decoding threads, joins "Pro Audio" when `LARP_AUDIO_MMCSS` asks; nothing otherwise.
pub fn join_pro_audio() {
    if !audio_asked() {
        return;
    }
    let mut index = 0u32;
    // SAFETY: a NUL-terminated task name and room for its index.
    let joined = !unsafe { windows_sys::Win32::System::Threading::AvSetMmThreadCharacteristicsW(PRO_AUDIO.as_ptr(), &mut index) }.is_null();
    static SAID: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];
    if SAID[usize::from(!joined)].fetch_add(1, Relaxed) == 0 {
        if joined {
            tracing::info!("sound: the decoding threads join MMCSS \"Pro Audio\" (LARP_AUDIO_MMCSS)");
        } else {
            tracing::warn!(
                "sound: Windows would not let a decoding thread join MMCSS \"Pro Audio\" ({}); sound may crackle on a busy CPU. Check the \
                 Multimedia Class Scheduler service (Get-Service MMCSS)",
                std::io::Error::last_os_error()
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sounds_task_name_is_pro_audio() {
        let name: String = PRO_AUDIO[..9].iter().map(|&c| char::from(c as u8)).collect();
        assert_eq!((name.as_str(), PRO_AUDIO[9]), ("Pro Audio", 0));
    }

    #[test]
    fn meant_for_eight_cores_with_two_threads_each() {
        assert!(!meant_for(0), "unknown");
        assert!(!meant_for(12), "a 6-core, 12-thread CPU");
        assert!(meant_for(16) && meant_for(32));
    }

    #[test]
    fn the_task_name_is_games() {
        let name: String = GAMES[..5].iter().map(|&c| char::from(c as u8)).collect();
        assert_eq!((name.as_str(), GAMES[5]), ("Games", 0));
    }
}
