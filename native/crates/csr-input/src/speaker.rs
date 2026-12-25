//! DualSense speaker (`LARP_DS_SPEAKER`, on; `LARP_DS_SPEAKER_GAIN_DB`, 0;
//! `LARP_DS_POLICE_RADIO`, on): the sounds the PS5 build plays on the pad's
//! own speaker, and the police scanner radio, played on a wired DualSense's
//! speaker.
//!
//! csr: ported from larpcity/larp (`larp-hle` `modules/gameinput/speaker.rs`,
//! with its haptics player's channels 1 and 2 and the HID loop's audio path:
//! `crate::haptics`, `crate::playstation`), unchanged in what it writes to
//! the title (the same program build; every site byte-checked as there).
//! Not testable here (no DualSense): the log says whether it hooked
//! ("ds speaker: ..."). Read from the environment at the start (larp's F10
//! rows are not on this engine's menu yet).
//!
//! larp has it from larp-more-better (larp-frontier lineage, GPL-3.0-or-later;
//! published in its v0.6.2 source tree `309fb14f1f`, as of `lmb/main`
//! `af6892cd7f`: `crates/larp-hle/src/modules/gameinput/haptics.rs` and
//! `playstation.rs`, its #132). The title-side code below is theirs; the
//! gating around it is ours.
//!
//! How it goes. Sounds meant for the pad's speaker carry effect route 6. The
//! Xbox build turns them into route 2 (the main output) where its mixer
//! rewrites routes (`ROUTE_REWRITE`), and has no mix group for them. The
//! patches here make a 2-channel `Pad` mix group next to `PadHaptics` when
//! the title makes that one (`PAD_HAPTICS_TAIL`), give route 6 that group
//! (the route-to-group switch's case 6, `ROUTE_TABLE`, and a send at the
//! mixer's route-6 case, `ROUTE6_BRANCH`), and make the rewrite read its
//! route from a slot of ours: 2 (as the title has it) unless the speaker
//! is live, 6 while it is. The police radio's emitters take route 6 as well
//! while the speaker is live (`RADIO_GROUP_STORE`), and a playing radio is
//! restarted once when that changes, so it moves at once (`RADIO_UPDATE`).
//! The haptics player (`super::haptics`) copies the `Pad` group into its
//! ring and plays it on channels 1 and 2 of the pad's 4-channel USB audio
//! endpoint; the pad's HID loop (`super::playstation`) points those
//! channels at the speaker rather than the headphone jack.
//!
//! Ours, so nothing changes without a wired DualSense:
//! - the title is patched only at the start, only when a DualSense is on
//!   USB then, the option is on and the haptics mixer hook is in. Otherwise
//!   no byte of the title's audio code is touched (a pad connected later
//!   needs a restart for the speaker; its haptics start as before).
//! - the sounds go to the pad only while all of these hold: the option is
//!   on, the haptics player plays on the pad's USB endpoint, and a pad's HID
//!   loop has had the speaker path written (no headphones in its jack). Any
//!   one ending (unplugged, Bluetooth, headphones, the option off) puts
//!   route 6 back to 2, the title's own, at once.

#![allow(dead_code, reason = "larp's menu lines (status) wait for rows on this engine's menu")]
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicUsize, Ordering};

// The title's code and data (build 1.0.2.1 offsets, every one byte-checked
// before anything is written).
const MANAGER_GROUP_COUNT: usize = 0x14;
const MANAGER_GROUPS: usize = 0x18;
const GROUP_SIZE: usize = 0x820;
const GROUP_CAPACITY: usize = 0x10;
const REGISTERED: usize = 0x1240;
const REGISTERED_COUNT: usize = 0x12d0;
const REGISTERED_MAX: i32 = ((REGISTERED_COUNT - REGISTERED) / 8) as i32;

/// The tail jump of the function that makes `PadHaptics` (to the group
/// registration), the registration and the group maker.
const PAD_HAPTICS_TAIL: usize = 0x5cb_302b;
const PAD_HAPTICS_TAIL_BYTES: [u8; 5] = [0xe9, 0x70, 0x8a, 0xc4, 0xff];
const REGISTER_GROUP: usize = 0x58f_baa0;
const REGISTER_GROUP_PROLOGUE: [u8; 7] = [0x48, 0x63, 0x81, 0xd0, 0x12, 0x00, 0x00];
const CREATE_GROUP: usize = 0x180_e380;
const CREATE_GROUP_PROLOGUE: [u8; 12] = [0x41, 0x57, 0x41, 0x56, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xec, 0x38];
/// The route-to-group switch's jump table (routes 2..=14, relative to the
/// table). Route 6's case returns group 0 (`xor eax, eax` at the head,
/// then `ret`), as route 2's.
const ROUTE_TABLE: usize = 0x674_f470;
const ROUTE_FIRST: usize = 2;
const ROUTE_SPEAKER: usize = 6;
const ROUTE_HAPTICS: usize = 7;
const ROUTE_NONE_TARGET: usize = 0x4de_7317;
const ROUTE_HAPTICS_TARGET: usize = 0x4de_7344;
/// `mov edi, 2; jmp ROUTE_REWRITE_NEXT`: a pad-speaker sound to route 2.
const ROUTE_REWRITE: usize = 0x4de_69cf;
const ROUTE_REWRITE_BYTES: [u8; 10] = [0xbf, 0x02, 0x00, 0x00, 0x00, 0xe9, 0xdf, 0xfd, 0xff, 0xff];
const ROUTE_REWRITE_NEXT: usize = 0x4de_67b8;
/// The mixer's `cmp ebp, 6; je ROUTE6_CASE`, and the send it can add.
const ROUTE6_BRANCH: usize = 0x4de_6bc0;
const ROUTE6_BRANCH_BYTES: [u8; 6] = [0x0f, 0x84, 0xf6, 0x03, 0x00, 0x00];
const ROUTE6_CASE: usize = 0x4de_6fbc;
const SEND: usize = 0x4de_7800;
const SEND_PROLOGUE: [u8; 9] = [0x48, 0x83, 0xec, 0x48, 0x83, 0xf9, 0xff, 0x74, 0x43];
const NO_GROUP: u32 = u32::MAX;
const PAD_CHANNELS: u32 = 2;

/// The police radio emitter's group store (`mov [r12+0x382], ax`), its
/// route byte, and its per-frame update (4 integer arguments, none on the
/// stack); the handle's sound and the stop the title uses.
const RADIO_GROUP_STORE: usize = 0xb9_a3bd;
const RADIO_GROUP_STORE_BYTES: [u8; 9] = [0x66, 0x41, 0x89, 0x84, 0x24, 0x82, 0x03, 0x00, 0x00];
const RADIO_GROUP_STORE_NEXT: usize = RADIO_GROUP_STORE + RADIO_GROUP_STORE_BYTES.len();
const RADIO_ROUTE_STORE: [u8; 9] = [0x41, 0xc6, 0x84, 0x24, 0x94, 0x03, 0x00, 0x00, 0x06];
const RADIO_UPDATE: usize = 0xb9_9f80;
const RADIO_UPDATE_PROLOGUE: [u8; 19] = [
    0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53, 0x48, 0x81, 0xec, 0x08, 0x04, 0x00, 0x00,
];
const RADIO_SOUND_B: usize = 0x18;
const SOUND_OF_HANDLE: usize = 0x4da_31b0;
const SOUND_OF_HANDLE_PROLOGUE: [u8; 5] = [0x44, 0x0f, 0xb6, 0x41, 0x06];
const SOUND_STOP: usize = 0x95_19a0;
const SOUND_STOP_PROLOGUE: [u8; 6] = [0x41, 0x56, 0x56, 0x57, 0x55, 0x53];
const SOUND_STOP_HASH: u32 = 0x7585_d45d;
const RADIO_SEEN_MAX: usize = 64;

/// The speaker level's range in dB (the variable and the file; the menu
/// offers -12..+6).
pub(super) const GAIN_DB_RANGE: std::ops::RangeInclusive<f64> = -24.0..=24.0;

/// The option (default on: it does something only with a wired DualSense).
static ENABLED: AtomicBool = AtomicBool::new(true);
/// The police radio to the speaker too (default on, with the speaker).
static RADIO: AtomicBool = AtomicBool::new(true);
/// Linear speaker gain, f32 bits (1.0).
static GAIN: AtomicU32 = AtomicU32::new(0x3f80_0000);
/// The haptics player plays on the pad's USB endpoint.
static PLAYING: AtomicBool = AtomicBool::new(false);
/// Wired DualSense pads whose speaker path was written.
static PATHS: AtomicU32 = AtomicU32::new(0);
/// Why the title is not patched ([`Skipped`]), or 0 when it is.
static SKIPPED: AtomicU8 = AtomicU8::new(Skipped::NotYet as u8);
static PAD_GROUP: AtomicUsize = AtomicUsize::new(0);
static PAD_ROUTE: AtomicU32 = AtomicU32::new(NO_GROUP);
static PAD_MANAGER: AtomicUsize = AtomicUsize::new(0);
static ROUTED: AtomicU32 = AtomicU32::new(0);
static IMAGE: AtomicUsize = AtomicUsize::new(0);
/// Our page's route slot (u32, read by the title's rewrite) and radio flag.
static ROUTE_SLOT: AtomicUsize = AtomicUsize::new(0);
static RADIO_SLOT: AtomicUsize = AtomicUsize::new(0);
/// Bumped each time the radio's route changes; 0 before the first change.
static RADIO_GEN: AtomicU32 = AtomicU32::new(0);
static RADIO_WAS_ON: AtomicBool = AtomicBool::new(false);
static RADIO_SEEN: Mutex<Vec<(usize, u32)>> = Mutex::new(Vec::new());
static RADIO_ORIGINAL: AtomicUsize = AtomicUsize::new(0);

/// Why the speaker is not hooked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub(super) enum Skipped {
    /// Hooked.
    No = 0,
    /// Not decided yet (before the start's install).
    NotYet = 1,
    /// The option was off at the start.
    Off = 2,
    /// No DualSense on USB at the start.
    NoWiredDualSense = 3,
    /// The haptics mixer hook is not in (`LARP_DS_HAPTICS=0`, `LARP_DUALSENSE=0`).
    NoHaptics = 4,
    /// The title's code is not the expected (another build), or a write failed.
    NotThisBuild = 5,
}

impl Skipped {
    fn from_u8(v: u8) -> Self {
        match v {
            0 => Skipped::No,
            2 => Skipped::Off,
            3 => Skipped::NoWiredDualSense,
            4 => Skipped::NoHaptics,
            5 => Skipped::NotThisBuild,
            _ => Skipped::NotYet,
        }
    }
}

/// Whether to patch the title at the start: the option on, the haptics
/// mixer hooked (its player feeds the speaker) and a DualSense on USB.
pub(super) fn install_decision(enabled: bool, haptics_hooked: bool, wired_dualsense: bool) -> Skipped {
    if !enabled {
        Skipped::Off
    } else if !haptics_hooked {
        Skipped::NoHaptics
    } else if !wired_dualsense {
        Skipped::NoWiredDualSense
    } else {
        Skipped::No
    }
}

/// The linear gain for `db` (clamped to [`GAIN_DB_RANGE`]); 1 for NaN or an
/// infinity.
pub(super) fn linear_gain(db: f64) -> f32 {
    if !db.is_finite() {
        return 1.0;
    }
    10f64.powf(db.clamp(*GAIN_DB_RANGE.start(), *GAIN_DB_RANGE.end()) / 20.0) as f32
}

/// The route the title's rewrite gives a pad-speaker sound: 6 (the `Pad`
/// group) while the speaker is live, else 2, the title's own.
pub(super) const fn rewrite_route(live: bool) -> u32 {
    if live { 6 } else { 2 }
}

/// The group route 6 goes to: the `Pad` group while the speaker is live,
/// else 0, as the title's case 6 returns.
pub(super) fn route_six_group(live: bool, pad_route: u32) -> i32 {
    if live && pad_route != NO_GROUP { pad_route as i32 } else { 0 }
}

/// The haptics player's state that the speaker needs, and the option: the
/// sounds may go to the pad once its HID loop has pointed them at the
/// speaker.
pub(super) fn ready() -> bool {
    is_ready(
        ENABLED.load(Ordering::Relaxed),
        PLAYING.load(Ordering::Acquire),
        crate::haptics::capturing(),
        PAD_GROUP.load(Ordering::Acquire),
        PAD_ROUTE.load(Ordering::Acquire),
    )
}

/// [`ready`] from its parts: the option, the player on the pad's endpoint,
/// the haptics capture, and the `Pad` group made.
pub(super) fn is_ready(enabled: bool, playing: bool, capturing: bool, group: usize, route: u32) -> bool {
    enabled && playing && capturing && group != 0 && route != NO_GROUP
}

/// Whether route 6 goes to the pad now.
pub(super) fn live() -> bool {
    ready() && PATHS.load(Ordering::Acquire) > 0
}

fn radio_on() -> bool {
    RADIO.load(Ordering::Relaxed) && live()
}

/// Puts the route slot and the radio flag where the state says, and moves a
/// playing radio when its route changed.
pub(super) fn refresh() {
    // One at a time (the player, the pads' HID loops and the menu all call
    // this), so a stale reading never lands after a fresher one. Not called
    // from the title's per-frame hooks (once from its group making), and it
    // takes no other lock while held.
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let live = live();
    let slot = ROUTE_SLOT.load(Ordering::Acquire);
    if slot != 0 {
        // SAFETY: a u32 of our page, alive for the process.
        unsafe { (*(slot as *const AtomicU32)).store(rewrite_route(live), Ordering::Relaxed) };
    }
    let on = radio_on();
    let flag = RADIO_SLOT.load(Ordering::Acquire);
    if flag != 0 {
        // SAFETY: as above.
        unsafe { (*(flag as *const AtomicU32)).store(u32::from(on), Ordering::Relaxed) };
    }
    if RADIO_WAS_ON.swap(on, Ordering::AcqRel) != on {
        RADIO_GEN.fetch_add(1, Ordering::AcqRel);
    }
}

/// The haptics player started (or stopped) playing on the pad's endpoint.
pub(super) fn set_playing(playing: bool) {
    if PLAYING.swap(playing, Ordering::AcqRel) != playing {
        refresh();
    }
}

/// A pad's HID loop wrote the speaker path (`true`), or took it back or
/// ended with it written (`false`). Called in pairs.
pub(super) fn path_written(on: bool) {
    if on {
        PATHS.fetch_add(1, Ordering::AcqRel);
    } else {
        let _ = PATHS.fetch_update(Ordering::AcqRel, Ordering::Acquire, |n| n.checked_sub(1));
    }
    refresh();
}

/// Route-6 lookups sent to the pad since the last call (for `LARP_HAPTICS_LOG`).
pub(super) fn take_routed() -> u32 {
    ROUTED.swap(0, Ordering::Relaxed)
}

/// The `Pad` group (0 before the title made it, or when not hooked).
pub(super) fn pad_group() -> usize {
    PAD_GROUP.load(Ordering::Acquire)
}

/// The speaker's linear gain for the player; 0 with the option off.
pub(super) fn gain() -> f32 {
    if ENABLED.load(Ordering::Relaxed) { f32::from_bits(GAIN.load(Ordering::Relaxed)) } else { 0.0 }
}

/// F10 / file / `LARP_DS_SPEAKER` (`None`: the default, on).
pub(super) fn set_enabled(on: Option<bool>) {
    ENABLED.store(on.unwrap_or(true), Ordering::Relaxed);
    refresh();
}

/// F10 / file / `LARP_DS_SPEAKER_GAIN_DB` (`None`: 0 dB).
pub(super) fn set_gain_db(db: Option<f64>) {
    GAIN.store(linear_gain(db.unwrap_or(0.0)).to_bits(), Ordering::Relaxed);
}

/// F10 / file / `LARP_DS_POLICE_RADIO` (`None`: the default, on).
pub(super) fn set_radio(on: Option<bool>) {
    RADIO.store(on.unwrap_or(true), Ordering::Relaxed);
    refresh();
}

/// How the speaker stands, for the menu.
pub(super) fn status() -> String {
    match Skipped::from_u8(SKIPPED.load(Ordering::Acquire)) {
        Skipped::NotYet => String::new(),
        Skipped::Off => {
            if ENABLED.load(Ordering::Relaxed) {
                "Turned on after the start: takes effect at the next start.".to_owned()
            } else {
                String::new()
            }
        }
        Skipped::NoWiredDualSense => {
            "No DualSense on USB at the start: connect it by cable and restart to use its speaker.".to_owned()
        }
        Skipped::NoHaptics => "Needs DualSense USB haptics (on or auto) at the start.".to_owned(),
        Skipped::NotThisBuild => "Not hooked: the title's audio code is not the expected (another build?).".to_owned(),
        Skipped::No => {
            if !ENABLED.load(Ordering::Relaxed) {
                String::new()
            } else if live() {
                "Playing on the DualSense speaker.".to_owned()
            } else if !PLAYING.load(Ordering::Acquire) || !crate::haptics::capturing() {
                "Waiting for the DualSense's USB audio; until then these sounds stay on the main output.".to_owned()
            } else if PAD_GROUP.load(Ordering::Acquire) == 0 {
                "Waiting for the title's audio to start.".to_owned()
            } else {
                "Headphones in the pad (or its report not written): these sounds stay on the main output.".to_owned()
            }
        }
    }
}

/// The police radio's line: it follows the speaker.
pub(super) fn radio_status() -> String {
    match Skipped::from_u8(SKIPPED.load(Ordering::Acquire)) {
        Skipped::No | Skipped::NotYet => String::new(),
        _ => "Needs the DualSense speaker.".to_owned(),
    }
}

/// Whether `emitter`'s radio should be restarted for route generation
/// `generation` (once per emitter and generation; none before the first
/// change).
fn radio_needs_restart(seen: &mut Vec<(usize, u32)>, emitter: usize, generation: u32) -> bool {
    if generation == 0 {
        return false;
    }
    if let Some(entry) = seen.iter_mut().find(|(e, _)| *e == emitter) {
        if entry.1 == generation {
            return false;
        }
        entry.1 = generation;
        return true;
    }
    if seen.len() >= RADIO_SEEN_MAX {
        seen.remove(0);
    }
    seen.push((emitter, generation));
    true
}

/// Our code for the radio's group store, at `at`: the title's store, then
/// (with our flag's bit 0) route 6 into the emitter, then back to `back`.
fn radio_stub(at: usize, flag: usize, back: usize) -> Option<[u8; 44]> {
    let disp = i32::try_from(flag as i64 - (at + 19) as i64).ok()?;
    let mut c = [0u8; 44];
    c[0..9].copy_from_slice(&RADIO_GROUP_STORE_BYTES);
    // test dword [rip+disp], 1
    c[9..11].copy_from_slice(&[0xf7, 0x05]);
    c[11..15].copy_from_slice(&disp.to_le_bytes());
    c[15..19].copy_from_slice(&1u32.to_le_bytes());
    // jz over the route store
    c[19..21].copy_from_slice(&[0x74, 30 - 21]);
    c[21..30].copy_from_slice(&RADIO_ROUTE_STORE);
    // jmp [rip+0]; back
    c[30..32].copy_from_slice(&[0xff, 0x25]);
    c[36..44].copy_from_slice(&(back as u64).to_le_bytes());
    Some(c)
}

const SELECTOR_SIX_LEN: usize = 94;

/// Our code for the mixer's route-6 case: the volatile registers it uses
/// saved, a send of the sound to the group at `route` (a u32; the title's
/// send returns at once for `NO_GROUP`), then on to the title's `case`.
/// The stack stays 16-byte aligned at the call (5 pushes and 0x48), with
/// the callee's 0x20 bytes of home space below the two saved xmm.
fn selector_six(route: usize, send: usize, case: usize) -> [u8; SELECTOR_SIX_LEN] {
    let mut c = [0u8; SELECTOR_SIX_LEN];
    c[0..7].copy_from_slice(&[0x50, 0x51, 0x52, 0x41, 0x50, 0x41, 0x51]);
    c[7..11].copy_from_slice(&[0x48, 0x83, 0xec, 0x48]);
    c[11..17].copy_from_slice(&[0xc5, 0xf8, 0x11, 0x44, 0x24, 0x20]);
    c[17..23].copy_from_slice(&[0xc5, 0xf8, 0x11, 0x4c, 0x24, 0x30]);
    c[23..25].copy_from_slice(&[0x48, 0xb8]);
    c[25..33].copy_from_slice(&(route as u64).to_le_bytes());
    c[33..35].copy_from_slice(&[0x8b, 0x08]);
    c[35..39].copy_from_slice(&[0xc5, 0xca, 0x58, 0xce]);
    c[39..42].copy_from_slice(&[0x49, 0x89, 0xf8]);
    c[42..45].copy_from_slice(&[0x45, 0x31, 0xc9]);
    c[45..47].copy_from_slice(&[0x48, 0xb8]);
    c[47..55].copy_from_slice(&(send as u64).to_le_bytes());
    c[55..57].copy_from_slice(&[0xff, 0xd0]);
    c[57..63].copy_from_slice(&[0xc5, 0xf8, 0x10, 0x44, 0x24, 0x20]);
    c[63..69].copy_from_slice(&[0xc5, 0xf8, 0x10, 0x4c, 0x24, 0x30]);
    c[69..73].copy_from_slice(&[0x48, 0x83, 0xc4, 0x48]);
    c[73..80].copy_from_slice(&[0x41, 0x59, 0x41, 0x58, 0x5a, 0x59, 0x58]);
    c[80..86].copy_from_slice(&[0xff, 0x25, 0x00, 0x00, 0x00, 0x00]);
    c[86..94].copy_from_slice(&(case as u64).to_le_bytes());
    c
}

/// `je target` (6 bytes) placed at `at`.
fn branch_to(at: usize, target: usize) -> Option<[u8; 6]> {
    let rel = i32::try_from(target as i64 - (at + ROUTE6_BRANCH_BYTES.len()) as i64).ok()?;
    let mut je = [0x0f, 0x84, 0, 0, 0, 0];
    je[2..].copy_from_slice(&rel.to_le_bytes());
    Some(je)
}

/// `jmp [rip+0]; to`.
fn absolute_jump(to: usize) -> [u8; 14] {
    let mut j = [0xff, 0x25, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
    j[6..].copy_from_slice(&(to as u64).to_le_bytes());
    j
}

/// `jmp rel32` from `at` to `to`.
fn jump_rel(at: usize, to: usize) -> Option<[u8; 5]> {
    let rel = i32::try_from(to as i64 - (at + 5) as i64).ok()?;
    let mut j = [0xe9, 0, 0, 0, 0];
    j[1..].copy_from_slice(&rel.to_le_bytes());
    Some(j)
}

type CreateGroup = unsafe extern "system" fn(usize, *const u8, u32, u8, u8, i32) -> usize;
type RegisterGroup = unsafe extern "system" fn(usize, usize) -> usize;

/// In place of the tail jump that registers `PadHaptics`: the registration,
/// then our `Pad` group.
unsafe extern "system" fn after_pad_haptics(manager: usize, group: usize) -> usize {
    let base = IMAGE.load(Ordering::Acquire);
    // SAFETY: the title's functions (byte-checked), with the arguments its tail jump had.
    unsafe {
        let register = std::mem::transmute::<usize, RegisterGroup>(base + REGISTER_GROUP);
        let result = register(manager, group);
        make_pad_group(manager, std::mem::transmute::<usize, CreateGroup>(base + CREATE_GROUP), register);
        result
    }
}

/// Makes and registers the 2-channel `Pad` group once per manager, when it
/// has room.
unsafe fn make_pad_group(manager: usize, create: CreateGroup, register: RegisterGroup) {
    if manager == 0 || PAD_MANAGER.swap(manager, Ordering::AcqRel) == manager {
        return;
    }
    // SAFETY: the title's manager, on the thread making its groups.
    unsafe {
        let capacity = std::ptr::read_volatile((manager + GROUP_CAPACITY) as *const u32);
        let count = std::ptr::read_volatile((manager + MANAGER_GROUP_COUNT) as *const u32);
        let registered = std::ptr::read_volatile((manager + REGISTERED_COUNT) as *const i32);
        if count >= capacity || !(0..REGISTERED_MAX).contains(&registered) {
            tracing::warn!(
                count,
                capacity,
                registered,
                "ds speaker: no room for the Pad group; the pad speaker's sounds stay on the main output"
            );
            return;
        }
        let group = create(manager, c"Pad".as_ptr().cast(), PAD_CHANNELS, 1, 0, -1);
        let groups = std::ptr::read_volatile((manager + MANAGER_GROUPS) as *const usize);
        if group == 0 || groups == 0 || group < groups || !(group - groups).is_multiple_of(GROUP_SIZE) {
            tracing::warn!("ds speaker: the title did not make the Pad group");
            return;
        }
        register(manager, group);
        let Ok(id) = u32::try_from((group - groups) / GROUP_SIZE) else {
            return;
        };
        PAD_ROUTE.store(id, Ordering::Release);
        PAD_GROUP.store(group, Ordering::Release);
        refresh();
        tracing::info!(id, group = format_args!("{group:#x}"), "ds speaker: made the Pad group (route 6)");
    }
}

/// The route-to-group switch's case 6.
extern "system" fn speaker_route(_engine: usize, _route: u32, _flag: u32) -> i32 {
    let live = live();
    if live {
        ROUTED.fetch_add(1, Ordering::Relaxed);
    }
    route_six_group(live, PAD_ROUTE.load(Ordering::Acquire))
}

/// In front of the police radio's update: restarts a playing radio once
/// after its route changed, so it plays on its new route at once.
extern "system" fn radio_update(emitter: usize, a: usize, b: usize, c: usize) -> usize {
    let generation = RADIO_GEN.load(Ordering::Acquire);
    // Before the first change (always, without a live speaker) nothing is locked.
    let restart = generation != 0
        && emitter != 0
        && radio_needs_restart(&mut RADIO_SEEN.lock().unwrap_or_else(|e| e.into_inner()), emitter, generation);
    let base = IMAGE.load(Ordering::Acquire);
    if restart && base != 0 {
        // SAFETY: the title's own lookup and stop (byte-checked), on its thread.
        unsafe {
            let sound_of: extern "system" fn(usize) -> usize = std::mem::transmute(base + SOUND_OF_HANDLE);
            let stop: extern "system" fn(usize, u8, u32) = std::mem::transmute(base + SOUND_STOP);
            let sound = sound_of(emitter + RADIO_SOUND_B);
            if sound != 0 {
                stop(sound, 1, SOUND_STOP_HASH);
                tracing::info!(emitter = format_args!("{emitter:#x}"), "ds speaker: police radio restarted on its new route");
            }
        }
    }
    // SAFETY: our trampoline: the displaced prologue, then the rest of the update.
    let original: extern "system" fn(usize, usize, usize, usize) -> usize =
        unsafe { std::mem::transmute(RADIO_ORIGINAL.load(Ordering::Acquire)) };
    original(emitter, a, b, c)
}

/// A page of ours within reach of rel32 jumps from the image.
#[cfg(windows)]
unsafe fn alloc_near(base: usize) -> *mut u8 {
    use windows_sys::Win32::System::Memory::{MEM_COMMIT, MEM_RESERVE, PAGE_EXECUTE_READWRITE, VirtualAlloc};
    const GRANULE: usize = 0x1_0000;
    const REACH: usize = 0x6000_0000;
    let mut at = (base & !(GRANULE - 1)).saturating_sub(GRANULE);
    let lowest = base.saturating_sub(REACH).max(GRANULE);
    while at >= lowest {
        // SAFETY: asks for a page at a free address; null when taken.
        let page = unsafe { VirtualAlloc(at as *const _, 0x1000, MEM_COMMIT | MEM_RESERVE, PAGE_EXECUTE_READWRITE) };
        if !page.is_null() {
            return page.cast();
        }
        at -= GRANULE;
    }
    std::ptr::null_mut()
}

/// A switch's word: on, off, or not said.
fn switch(value: Option<&str>) -> Option<bool> {
    match value.map(|v| v.trim().to_ascii_lowercase()).as_deref() {
        Some("0" | "off" | "false" | "no") => Some(false),
        Some("1" | "on" | "true" | "yes") => Some(true),
        _ => None,
    }
}

/// `LARP_DS_SPEAKER`, `LARP_DS_SPEAKER_GAIN_DB` and `LARP_DS_POLICE_RADIO`, those that are set: what F10's rows (`settings.ini`, which
/// may have been read already) chose stays where no variable says otherwise.
fn from_env() {
    if let Some(on) = switch(std::env::var("LARP_DS_SPEAKER").ok().as_deref()) {
        set_enabled(Some(on));
    }
    if let Some(db) = std::env::var("LARP_DS_SPEAKER_GAIN_DB").ok().and_then(|v| v.trim().parse::<f64>().ok()) {
        set_gain_db(Some(db));
    }
    if let Some(on) = switch(std::env::var("LARP_DS_POLICE_RADIO").ok().as_deref()) {
        set_radio(Some(on));
    }
}

/// Patches the title for the speaker when [`install_decision`] says so.
///
/// # Safety
/// The image of `size` bytes at `base` is mapped and none of it runs yet.
#[cfg(windows)]
pub(super) unsafe fn install(base: usize, size: usize, haptics_hooked: bool, wired_dualsense: bool) {
    from_env();
    let decision = install_decision(ENABLED.load(Ordering::Relaxed), haptics_hooked, wired_dualsense);
    if decision != Skipped::No {
        SKIPPED.store(decision as u8, Ordering::Release);
        tracing::info!(?decision, "ds speaker: the title's audio is not patched");
        return;
    }
    // SAFETY: as the caller says.
    if unsafe { hook(base, size) } {
        SKIPPED.store(Skipped::No as u8, Ordering::Release);
        refresh();
        tracing::info!(
            radio = RADIO.load(Ordering::Relaxed),
            "ds speaker: hooked; the pad speaker's sounds go to a wired DualSense while it plays (LARP_DS_SPEAKER, LARP_DS_SPEAKER_GAIN_DB, LARP_DS_POLICE_RADIO)"
        );
    } else {
        SKIPPED.store(Skipped::NotThisBuild as u8, Ordering::Release);
        tracing::warn!("ds speaker: not hooked (the title's audio code is not the expected); its sounds stay on the main output");
    }
}

/// The patches: everything checked and built first, the sites made
/// writable all together, then written.
#[cfg(windows)]
unsafe fn hook(base: usize, size: usize) -> bool {
    use windows_sys::Win32::System::Memory::{PAGE_EXECUTE_READWRITE, VirtualProtect};
    let entry = |route: usize| ROUTE_TABLE + (route - ROUTE_FIRST) * 4;
    let checks: [(usize, &[u8]); 10] = [
        (PAD_HAPTICS_TAIL, &PAD_HAPTICS_TAIL_BYTES),
        (ROUTE_REWRITE, &ROUTE_REWRITE_BYTES),
        (ROUTE6_BRANCH, &ROUTE6_BRANCH_BYTES),
        (SEND, &SEND_PROLOGUE),
        (RADIO_GROUP_STORE, &RADIO_GROUP_STORE_BYTES),
        (RADIO_UPDATE, &RADIO_UPDATE_PROLOGUE),
        (SOUND_OF_HANDLE, &SOUND_OF_HANDLE_PROLOGUE),
        (SOUND_STOP, &SOUND_STOP_PROLOGUE),
        (REGISTER_GROUP, &REGISTER_GROUP_PROLOGUE),
        (CREATE_GROUP, &CREATE_GROUP_PROLOGUE),
    ];
    if checks.iter().any(|&(at, bytes)| at + bytes.len() > size) || entry(ROUTE_HAPTICS) + 4 > size {
        return false;
    }
    // SAFETY: inside the mapped image (checked above).
    let bytes = |at: usize, len: usize| unsafe { std::slice::from_raw_parts((base + at) as *const u8, len) };
    // SAFETY: as above.
    let table = |route: usize| unsafe { std::ptr::read_unaligned((base + entry(route)) as *const i32) };
    let points_at = |route: usize, target: usize| ROUTE_TABLE as i64 + i64::from(table(route)) == target as i64;
    if checks.iter().any(|&(at, want)| bytes(at, want.len()) != want)
        || !points_at(ROUTE_SPEAKER, ROUTE_NONE_TARGET)
        || !points_at(ROUTE_HAPTICS, ROUTE_HAPTICS_TARGET)
    {
        return false;
    }
    // SAFETY: a page of our own.
    let page = unsafe { alloc_near(base) };
    if page.is_null() {
        return false;
    }
    let page = page as usize;
    let tail_stub = page;
    let route_stub = page + 16;
    let rewrite_stub = page + 32;
    let slot = page + 64;
    let radio_flag = page + 72;
    let radio_at = page + 96;
    let update_trampoline = page + 160;
    let update_stub = page + 208;
    let selector_stub = page + 240;
    let rel = |from: usize, to: usize| i32::try_from(to as i64 - from as i64).ok();
    let (
        Some(tail),
        Some(route_rel),
        Some(rewrite),
        Some(slot_rel),
        Some(update_jump),
        Some(radio),
        Some(radio_jump5),
        Some(selector_branch),
    ) = (
        jump_rel(base + PAD_HAPTICS_TAIL, tail_stub),
        rel(base + ROUTE_TABLE, route_stub),
        jump_rel(base + ROUTE_REWRITE, rewrite_stub),
        rel(rewrite_stub + 6, slot),
        jump_rel(base + RADIO_UPDATE, update_stub),
        radio_stub(radio_at, radio_flag, base + RADIO_GROUP_STORE_NEXT),
        jump_rel(base + RADIO_GROUP_STORE, radio_at),
        branch_to(base + ROUTE6_BRANCH, selector_stub),
    )
    else {
        return false;
    };
    let selector = selector_six(std::ptr::from_ref(&PAD_ROUTE) as usize, base + SEND, base + ROUTE6_CASE);
    IMAGE.store(base, Ordering::Release);
    // SAFETY: our page, laid out above; nothing reaches it before the writes below.
    unsafe {
        let after = absolute_jump(after_pad_haptics as unsafe extern "system" fn(usize, usize) -> usize as usize);
        std::ptr::copy_nonoverlapping(after.as_ptr(), tail_stub as *mut u8, after.len());
        let route = absolute_jump(speaker_route as extern "system" fn(usize, u32, u32) -> i32 as usize);
        std::ptr::copy_nonoverlapping(route.as_ptr(), route_stub as *mut u8, route.len());
        // mov edi, [rip+slot]; jmp ROUTE_REWRITE_NEXT
        let mut load = [0x8b, 0x3d, 0, 0, 0, 0];
        load[2..].copy_from_slice(&slot_rel.to_le_bytes());
        std::ptr::copy_nonoverlapping(load.as_ptr(), rewrite_stub as *mut u8, load.len());
        let on = absolute_jump(base + ROUTE_REWRITE_NEXT);
        std::ptr::copy_nonoverlapping(on.as_ptr(), (rewrite_stub + 6) as *mut u8, on.len());
        (*(slot as *const AtomicU32)).store(rewrite_route(false), Ordering::Relaxed);
        std::ptr::copy_nonoverlapping(radio.as_ptr(), radio_at as *mut u8, radio.len());
        (*(radio_flag as *const AtomicU32)).store(0, Ordering::Relaxed);
        std::ptr::copy_nonoverlapping(RADIO_UPDATE_PROLOGUE.as_ptr(), update_trampoline as *mut u8, RADIO_UPDATE_PROLOGUE.len());
        let back = absolute_jump(base + RADIO_UPDATE + RADIO_UPDATE_PROLOGUE.len());
        std::ptr::copy_nonoverlapping(back.as_ptr(), (update_trampoline + RADIO_UPDATE_PROLOGUE.len()) as *mut u8, back.len());
        let ours = absolute_jump(radio_update as extern "system" fn(usize, usize, usize, usize) -> usize as usize);
        std::ptr::copy_nonoverlapping(ours.as_ptr(), update_stub as *mut u8, ours.len());
        std::ptr::copy_nonoverlapping(selector.as_ptr(), selector_stub as *mut u8, selector.len());
    }
    RADIO_ORIGINAL.store(update_trampoline, Ordering::Release);
    ROUTE_SLOT.store(slot, Ordering::Release);
    RADIO_SLOT.store(radio_flag, Ordering::Release);
    let mut radio_jump = [0xe9, 0, 0, 0, 0, 0x0f, 0x1f, 0x40, 0x00];
    radio_jump[..5].copy_from_slice(&radio_jump5);
    let writes: [(usize, &[u8]); 6] = [
        (base + PAD_HAPTICS_TAIL, &tail),
        (base + entry(ROUTE_SPEAKER), &route_rel.to_le_bytes()),
        (base + ROUTE6_BRANCH, &selector_branch),
        (base + ROUTE_REWRITE, &rewrite),
        (base + RADIO_GROUP_STORE, &radio_jump),
        (base + RADIO_UPDATE, &update_jump),
    ];
    // All writable first: a site that will not be leaves the title untouched.
    let mut olds = [0u32; 6];
    for (i, &(at, bytes)) in writes.iter().enumerate() {
        // SAFETY: inside the image (checked above).
        if unsafe { VirtualProtect(at as *const _, bytes.len(), PAGE_EXECUTE_READWRITE, &mut olds[i]) } == 0 {
            for j in (0..i).rev() {
                let mut old = 0;
                // SAFETY: as above; puts back what was changed.
                unsafe { VirtualProtect(writes[j].0 as *const _, writes[j].1.len(), olds[j], &mut old) };
            }
            ROUTE_SLOT.store(0, Ordering::Release);
            RADIO_SLOT.store(0, Ordering::Release);
            return false;
        }
    }
    for &(at, bytes) in &writes {
        // SAFETY: writable (above); nothing of the title runs yet.
        unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), at as *mut u8, bytes.len()) };
    }
    for (i, &(at, bytes)) in writes.iter().enumerate().rev() {
        let mut old = 0;
        // SAFETY: as above.
        unsafe { VirtualProtect(at as *const _, bytes.len(), olds[i], &mut old) };
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn switches_read_as_larps_rows() {
        assert_eq!([switch(None), switch(Some(" Off ")), switch(Some("1")), switch(Some("x"))], [None, Some(false), Some(true), None]);
    }

    #[test]
    fn the_title_is_patched_only_with_the_option_haptics_and_a_wired_dualsense() {
        assert_eq!(install_decision(true, true, true), Skipped::No);
        assert_eq!(install_decision(false, true, true), Skipped::Off);
        assert_eq!(install_decision(true, false, true), Skipped::NoHaptics);
        assert_eq!(install_decision(true, true, false), Skipped::NoWiredDualSense);
        assert_eq!(install_decision(false, false, false), Skipped::Off);
    }

    #[test]
    fn not_live_keeps_the_titles_routes() {
        // The title's own: route 6 rewritten to 2, its case returning group 0.
        assert_eq!(rewrite_route(false), 2);
        assert_eq!(route_six_group(false, 17), 0);
        assert_eq!(route_six_group(true, NO_GROUP), 0);
        assert_eq!(rewrite_route(true), 6);
        assert_eq!(route_six_group(true, 17), 17);
    }

    #[test]
    fn speaker_gain_is_decibels_clamped_and_safe() {
        assert!((linear_gain(0.0) - 1.0).abs() < 1e-6);
        assert!((linear_gain(6.0) - 1.995_262).abs() < 1e-4);
        assert!((linear_gain(-12.0) - 0.251_189).abs() < 1e-4);
        assert!((linear_gain(60.0) - linear_gain(24.0)).abs() < 1e-6);
        assert!((linear_gain(-60.0) - linear_gain(-24.0)).abs() < 1e-6);
        assert_eq!(linear_gain(f64::NAN), 1.0);
        assert_eq!(linear_gain(f64::INFINITY), 1.0);
    }

    #[test]
    fn a_radio_restarts_once_per_route_change() {
        let mut seen = Vec::new();
        assert!(!radio_needs_restart(&mut seen, 0x10, 0), "nothing before the first change");
        assert!(seen.is_empty());
        assert!(radio_needs_restart(&mut seen, 0x10, 1));
        assert!(!radio_needs_restart(&mut seen, 0x10, 1));
        assert!(radio_needs_restart(&mut seen, 0x20, 1));
        assert!(radio_needs_restart(&mut seen, 0x10, 2));
        assert!(!radio_needs_restart(&mut seen, 0x10, 2));
        for e in 0..(RADIO_SEEN_MAX * 2) {
            radio_needs_restart(&mut seen, 0x1000 + e, 3);
        }
        assert_eq!(seen.len(), RADIO_SEEN_MAX, "bounded");
    }

    #[test]
    fn the_radio_stub_stores_the_group_then_route_6_on_the_flag_and_jumps_back() {
        let at = 0x7ff0_0000_0060;
        let flag = 0x7ff0_0000_0048;
        let back = 0x1_40b9_a3c6;
        let c = radio_stub(at, flag, back).unwrap();
        assert_eq!(c[0..9], RADIO_GROUP_STORE_BYTES);
        assert_eq!(c[9..11], [0xf7, 0x05]);
        let disp = i32::from_le_bytes(c[11..15].try_into().unwrap());
        assert_eq!((at as i64 + 19 + i64::from(disp)) as usize, flag);
        assert_eq!(u32::from_le_bytes(c[15..19].try_into().unwrap()), 1);
        assert_eq!(c[19..21], [0x74, 9], "jz lands on the jump back");
        assert_eq!(c[21..30], RADIO_ROUTE_STORE);
        assert_eq!(c[30..36], [0xff, 0x25, 0, 0, 0, 0]);
        assert_eq!(u64::from_le_bytes(c[36..44].try_into().unwrap()) as usize, back);
        assert!(radio_stub(0x7ff0_0000_0000, 0x1000, back).is_none(), "flag out of rel32 reach");
    }

    #[test]
    fn the_route_6_selector_saves_sends_restores_and_goes_on() {
        let c = selector_six(0x1111_2222_3333, 0x1_44de_7800, 0x1_44de_6fbc);
        // push rax, rcx, rdx, r8, r9 / pop r9, r8, rdx, rcx, rax: balanced, 16-aligned at the call.
        assert_eq!(c[0..7], [0x50, 0x51, 0x52, 0x41, 0x50, 0x41, 0x51]);
        assert_eq!(c[73..80], [0x41, 0x59, 0x41, 0x58, 0x5a, 0x59, 0x58]);
        assert_eq!((5 * 8 + 0x48) % 16, 0);
        assert_eq!(u64::from_le_bytes(c[25..33].try_into().unwrap()), 0x1111_2222_3333);
        assert_eq!(u64::from_le_bytes(c[47..55].try_into().unwrap()), 0x1_44de_7800);
        assert_eq!(c[55..57], [0xff, 0xd0], "call rax");
        assert_eq!(u64::from_le_bytes(c[86..94].try_into().unwrap()), 0x1_44de_6fbc);
    }

    #[test]
    fn jumps_reach_their_targets() {
        let je = branch_to(0x1_44de_6bc0, 0x1_44de_6fbc).unwrap();
        assert_eq!(je, ROUTE6_BRANCH_BYTES, "the title's own branch re-encodes to itself");
        let j = jump_rel(0x1000, 0x2000).unwrap();
        assert_eq!(j[0], 0xe9);
        assert_eq!(0x1000 + 5 + i64::from(i32::from_le_bytes(j[1..].try_into().unwrap())), 0x2000);
        assert!(jump_rel(0, 0x1_0000_0000).is_none());
        let a = absolute_jump(0x1234_5678_9abc);
        assert_eq!(a[..6], [0xff, 0x25, 0, 0, 0, 0]);
        assert_eq!(u64::from_le_bytes(a[6..].try_into().unwrap()), 0x1234_5678_9abc);
    }

    #[test]
    fn the_speaker_is_ready_only_with_everything_in_place() {
        assert!(is_ready(true, true, true, 0x1000, 9));
        assert!(!is_ready(false, true, true, 0x1000, 9), "option off");
        assert!(!is_ready(true, false, true, 0x1000, 9), "not playing on the pad's endpoint");
        assert!(!is_ready(true, true, false, 0x1000, 9), "haptics capture off");
        assert!(!is_ready(true, true, true, 0, 9), "no Pad group yet");
        assert!(!is_ready(true, true, true, 0x1000, NO_GROUP), "no Pad route");
    }

    #[test]
    fn pad_paths_pair_up_and_never_go_below_zero() {
        // Without the haptics capture (tests) nothing is live, whatever the paths.
        path_written(true);
        path_written(true);
        assert!(PATHS.load(Ordering::Acquire) >= 2);
        path_written(false);
        path_written(false);
        path_written(false);
        assert_eq!(PATHS.load(Ordering::Acquire), 0, "never below zero");
        assert!(!live());
    }
}
