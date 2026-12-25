//! Per-build addresses in known title builds.
//!
//! Only per-build offsets live here (nothing of the title
//! itself). Every lookup checks the build's hash first.

/// First 16 hex digits of the BLAKE3 of the Series X 1.0.2.1 executable.
const BUILD_1_0_2_1: &str = "b99f876b74d4a77f";

/// The watchdog's heartbeat (title+0x71b6338): a time three of the title's
/// functions store there as it advances. The watchdog thread looks at it
/// once a second and ends the process when it has not changed for 30 looks
/// in a row, or when a section the title marked as GPU work has been open
/// for 300 s (the loop's first form only). The handler it calls decodes
/// "GPU Loc Sig" and writes 0x4d8bd421 to address 0: the kill the crash
/// reports show. Only the watchdog reads the heartbeat, and only to see
/// whether it changed, so a value written to it from outside counts as
/// the title advancing.
const HEARTBEAT: usize = 0x71b6338;

/// The address of the title's watchdog heartbeat ([`HEARTBEAT`]) in the
/// image at `base` whose original BLAKE3 is `hash`; `None` for another build.
pub fn watchdog_heartbeat(base: usize, hash: &blake3::Hash) -> Option<usize> {
    hash.to_hex().starts_with(BUILD_1_0_2_1).then_some(base + HEARTBEAT)
}

// ---- csr: the watchdog told to quit (`LARP_TITLE_WATCHDOG=0`) ----------------------------------------------------------------------------

/// The watchdog's quit flag (bit 0 of the byte at title+0x71b6340): set, its thread leaves before it counts (found in VIctory-NVIDIA
/// #1428).
const WATCHDOG_QUIT: usize = 0x71b6340;
/// Where the watchdog kills the process: `mov dword ptr [0], 0x4d8bd421`.
const WATCHDOG_TRAP: usize = 0x23cf683;
const WATCHDOG_TRAP_BYTES: [u8; 11] = [0xc7, 0x04, 0x25, 0x00, 0x00, 0x00, 0x00, 0x21, 0xd4, 0x8b, 0x4d];

/// Whether `LARP_TITLE_WATCHDOG` (its value) tells the watchdog to quit: `0` or another off word.
fn watchdog_off(value: Option<&str>) -> bool {
    value.is_some_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "0" | "off" | "false" | "no"))
}

/// `LARP_TITLE_WATCHDOG=0` (opt-in, a debugging aid): the title's 30 s watchdog, which ends the game when its heartbeat stood still for
/// 30 looks (by writing to address 0, read as a crash), is told to quit: its flag is set again every half second, as the title may clear
/// it while it starts. A real hang then stays a hang (the stall watch still says what waits). Only in the image at `base` of build
/// `hash` whose trap is where it is in 1.0.2.1; whether it was told.
///
/// Lineage: larp (`apps/larp/src/run.rs` `quiet_title_watchdog`, `crates/larp-loader/src/hooks.rs` `watchdog_quit_flag`, larp-amd
/// picks155x; the flag found in VIctory-NVIDIA #1428), GPL-3.0-or-later.
pub fn quiet_watchdog(base: usize, hash: &str) -> bool {
    if !watchdog_off(std::env::var("LARP_TITLE_WATCHDOG").ok().as_deref()) {
        return false;
    }
    let mut trap = [0u8; WATCHDOG_TRAP_BYTES.len()];
    if !hash.to_ascii_lowercase().starts_with(BUILD_1_0_2_1) || !crate::crash::diagnostic_read(base + WATCHDOG_TRAP, &mut trap) || trap != WATCHDOG_TRAP_BYTES
    {
        tracing::warn!("LARP_TITLE_WATCHDOG=0: the title's watchdog is not where it is in 1.0.2.1; left alone");
        return false;
    }
    let flag = base + WATCHDOG_QUIT;
    let told = std::thread::Builder::new().name("csr-watchdog-off".into()).spawn(move || {
        // SAFETY: a writable byte of the title's image, mapped for as long as the process.
        let byte = unsafe { &*(flag as *const std::sync::atomic::AtomicU8) };
        loop {
            byte.fetch_or(1, std::sync::atomic::Ordering::SeqCst);
            std::thread::sleep(std::time::Duration::from_millis(500));
        }
    });
    match told {
        Ok(_) => {
            tracing::warn!("LARP_TITLE_WATCHDOG=0: the title's 30 s watchdog is told to quit; a real hang stays a hang");
            true
        }
        Err(e) => {
            tracing::warn!("LARP_TITLE_WATCHDOG=0: not told ({e})");
            false
        }
    }
}

// ---- csr: what is known of the places where the title ends itself -----------------------------------------------------------------------

/// A place where the title ends itself, with what is known of why and what the player can do about it.
#[derive(Debug)]
pub(crate) struct KnownEnd {
    /// Where in the title, as `+rva` (the crash report's first line has the module and the same offset).
    pub rvas: &'static [usize],
    pub cause: &'static str,
    pub what_helps: &'static str,
}

/// The ends of 1.0.2.1 whose cause is known, so the crash report says it beside the address.
///
/// Lineage: larp's `KNOWN_ENDS` (`crates/larp-loader/src/hooks.rs`, larp-amd picks155x, GPL-3.0-or-later), its table of known crash
/// addresses with the troubleshooting page's causes; the words are csr's (no setting there that csr lacks), and its two rows of the
/// translation layer's own render target pools are not here.
const KNOWN_ENDS: &[KnownEnd] = &[
    KnownEnd {
        rvas: &[0x3e4_2541],
        cause: "a file of the game's graphics texture database is missing from the game folder, so the title's lookup in it fails as it \
                enters the world",
        what_helps: "check the game's files (the launcher's Verify) and copy what is missing from a complete copy of the game; check that \
                     the folder the launcher names is the complete game folder",
    },
    KnownEnd {
        rvas: &[0x247_af2d],
        cause: "the title's check of its UI render-target pool, after the output was set to a size this build has no pool for",
        what_helps: "pick a resolution the menu offers (F1, Picture), or remove the resolution line from settings.ini in the player's folder",
    },
    KnownEnd {
        rvas: &[0x223_7178, 0x223_7320],
        cause: "the title could not open its archives: one is missing, damaged or renamed, or the game's program is not in the folder of \
                its archives",
        what_helps: "keep the game's program and its config file in the folder with its archive files, and check the game's files (the \
                     launcher's Verify)",
    },
    KnownEnd {
        // (+0x1330A44 and +0x1330A4A: the archive reader's inflate checks, vodka v0.9.2 #4904.)
        rvas: &[0x1ce_6e13, 0x29d_efb1, 0x133_0a44, 0x133_0a4a],
        cause: "an archive file of the game is cut short, filled with zeros or damaged (an interrupted copy or extraction can leave \
                one at its full size)",
        what_helps: "check the game's files (the launcher's Verify) and copy the damaged ones anew from your copy of the game",
    },
    KnownEnd {
        rvas: &[0x4dc_bc9d],
        cause: "the title could not set up the default playback device, went on without a sound output, and one of its sound command \
                buffers filled",
        what_helps: "pick another default playback device in Windows' sound settings, or turn Spatial sound on for it once, then start again",
    },
    KnownEnd {
        rvas: &[0x8f_67e7],
        cause: "a parallel batch of the title's job system found its small pool of contexts empty and broke instead of waiting; a batch \
                begun during a hitch can find it empty a few milliseconds before a context comes back",
        what_helps: "csr waits up to 5 s for a context there (LARP_FRAME_BATCH_GUARD); a crash here means none came back in time, or the \
                     break came another way: send the log",
    },
    KnownEnd {
        rvas: &[0x227_9daa],
        cause: "the title's own streaming deadlock check: it was paused for a scripted prestream while its stream pool was full, which \
                happens when far less card memory is free than the title is sized for",
        what_helps: "on 6 GB and 8 GB cards lower the texture quality, and close other programs that use card memory",
    },
    KnownEnd {
        rvas: &[0x221_5c35, 0x221_5da9, 0x23c_f683],
        cause: "the title's 30-second watchdog ended the game because its main loop stood still",
        what_helps: "start again; stalls.log beside crashes.log and the log's stacks say what stood still (LARP_STALL_S): send them",
    },
];

/// csr: places in other modules whose cause is known: the module's file name (any case) and the end, its offsets from the module's start.
///
/// Lineage: vodka v0.9.2's crash rules (`launcher/src-tauri/src/process/crash.rs` `NVIDIA_SITES`, #31 reported by Spood),
/// GPL-3.0-or-later.
const KNOWN_IN_MODULES: &[(&str, KnownEnd)] = &[(
    "nvwgf2umx.dll",
    KnownEnd {
        rvas: &[0x46_0b97, 0xfd_8ab9, 0xb1_722c, 0xb1_7200, 0x52_8d58],
        cause: "a fault in NVIDIA's background shader compiler, at a place seen with driver 621.47 (other drivers have it elsewhere or \
                not at all)",
        what_helps: "try another NVIDIA driver version; with frame generation off it is less likely",
    },
)];

/// What is known of an end that [`crate::locate`] names `located` (`module.dll+0x...`): in a module of [`KNOWN_IN_MODULES`].
pub(crate) fn known_in_module(located: &str) -> Option<&'static KnownEnd> {
    let (name, offset) = located.rsplit_once('+')?;
    let offset = usize::from_str_radix(offset.strip_prefix("0x")?, 16).ok()?;
    KNOWN_IN_MODULES.iter().find(|(module, end)| module.eq_ignore_ascii_case(name) && end.rvas.contains(&offset)).map(|(_, end)| end)
}

/// Where the title is mapped, its build the one [`KNOWN_ENDS`] is for; nought: nothing is known.
static TITLE: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// The crash report says what is known of the title's ends in the image at `base` whose original BLAKE3 is `hash`.
pub fn known_ends_in(base: usize, hash: &str) {
    if hash.to_ascii_lowercase().starts_with(BUILD_1_0_2_1) {
        TITLE.store(base, std::sync::atomic::Ordering::Relaxed);
    }
}

/// What is known of an end at `at`, whose module is mapped at `module` (`None`: no module's): only in the title, at a place of
/// [`KNOWN_ENDS`].
pub(crate) fn known_end(at: usize, module: Option<usize>) -> Option<&'static KnownEnd> {
    let base = TITLE.load(std::sync::atomic::Ordering::Relaxed);
    known_end_of(base, at, module)
}

fn known_end_of(base: usize, at: usize, module: Option<usize>) -> Option<&'static KnownEnd> {
    if base == 0 || module != Some(base) {
        return None;
    }
    let rva = at.checked_sub(base)?;
    KNOWN_ENDS.iter().find(|end| end.rvas.contains(&rva))
}

#[cfg(test)]
mod tests {
    use super::*;

    const BASE: usize = 0x7ff6_0000_0000;

    #[test]
    fn a_known_end_is_found_by_the_titles_module_and_address() {
        let end = known_end_of(BASE, BASE + 0x227_9daa, Some(BASE)).expect("the streaming deadlock check");
        assert!(end.cause.contains("streaming deadlock check"));
        // Both addresses of one entry give the same one.
        let boot = known_end_of(BASE, BASE + 0x1ce_6e13, Some(BASE)).unwrap();
        assert!(std::ptr::eq(boot, known_end_of(BASE, BASE + 0x29d_efb1, Some(BASE)).unwrap()));
        assert!(known_end_of(BASE, BASE + 0x23c_f683, Some(BASE)).unwrap().cause.contains("watchdog"));
    }

    #[test]
    fn the_archive_readers_checks_and_the_drivers_compiler_are_known() {
        let archive = known_end_of(BASE, BASE + 0x1ce_6e13, Some(BASE)).unwrap();
        for rva in [0x133_0a44, 0x133_0a4a] {
            assert!(std::ptr::eq(archive, known_end_of(BASE, BASE + rva, Some(BASE)).unwrap()));
        }
        assert!(known_in_module("nvwgf2umx.dll+0x460b97").unwrap().cause.contains("621.47"));
        assert!(known_in_module("NVWGF2UMX.DLL+0xb17200").is_some());
        for other in ["nvwgf2umx.dll+0x460b98", "amdxc64.dll+0x460b97", "nvwgf2umx.dll", "0x460b97", "nvwgf2umx.dll+460b97"] {
            assert!(known_in_module(other).is_none(), "{other}");
        }
    }

    #[test]
    fn another_module_build_or_address_is_not_known() {
        // The same offset in another module, or in none.
        assert!(known_end_of(BASE, 0x1_4000_0000 + 0x227_9daa, Some(0x1_4000_0000)).is_none());
        assert!(known_end_of(BASE, BASE + 0x227_9daa, None).is_none());
        // Another build: nothing was set.
        assert!(known_end_of(0, BASE + 0x227_9daa, Some(BASE)).is_none());
        // Beside a known one.
        assert!(known_end_of(BASE, BASE + 0x227_9dab, Some(BASE)).is_none());
        assert!(known_end_of(BASE, BASE, Some(BASE)).is_none());
    }

    #[test]
    fn every_entry_says_a_cause_and_what_helps_once_per_address() {
        let mut seen = Vec::new();
        for end in KNOWN_ENDS {
            assert!(!end.rvas.is_empty() && !end.cause.is_empty() && !end.what_helps.is_empty());
            for rva in end.rvas {
                assert!(!seen.contains(rva), "{rva:#x} is listed twice");
                seen.push(*rva);
            }
        }
    }

    #[test]
    fn the_watchdog_quits_only_for_an_off_word() {
        assert!(!watchdog_off(None));
        assert!(!watchdog_off(Some("1")));
        assert!(watchdog_off(Some(" 0")));
        assert!(watchdog_off(Some("off")));
        assert_eq!(WATCHDOG_TRAP_BYTES[7..], 0x4d8b_d421u32.to_le_bytes());
    }

    #[test]
    fn only_the_known_build_is_explained() {
        known_ends_in(BASE, "0000000000000000aa");
        assert_eq!(TITLE.load(std::sync::atomic::Ordering::Relaxed), 0);
        known_ends_in(BASE, "B99F876B74D4A77F03");
        assert!(known_end(BASE + 0x8f_67e7, Some(BASE)).is_some());
    }
}
