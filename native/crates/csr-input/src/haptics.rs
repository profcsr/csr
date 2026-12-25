//! DualSense haptics (`HUSTLER_DS_HAPTICS`, default on when a PlayStation
//! controller is detected; `0` disables): the PS5 build's haptic sounds,
//! played on the controller's actuators. Ported from lobomfz/VIctory-xmem#273
//! (`crates/victory-loader/src/haptics.rs`, f9b5585), Windows only.
//!
//! Sounds meant for the pad's actuators carry effect route 7, which both
//! builds' mixers send to the `PadHaptics` mix group. A mix group is one of
//! the title's software submixes: per channel, a buffer of 256 floats each
//! mixer frame (pointers at group+0x670, channel count at group+0x7d0). The
//! PS5 build hands that stereo submix to its pad's haptics port; the Xbox
//! build makes the same group but gives it no output (no sends, nothing at
//! group+0x7b0), so it reaches no speaker.
//!
//! A hook in front of the mixer's per-group output step (`0x144e59960`, run
//! on the title's mixer thread once per frame for each live group) copies
//! that group's two channels into a ring; a thread of ours plays the ring on
//! channels 3 and 4 (the actuators) of the controller's 4-channel USB audio
//! endpoint, "Speakers (DualSense Wireless Controller)", through WASAPI in
//! shared mode. Channels 1 and 2 (the pad's speaker) stay silent. When the
//! group has nothing to play the title skips it, and the endpoint plays
//! silence.
//!
//! Gain: the title's audio settings give haptics +14 dB on PC with a PS5
//! controller (`Haptics_PC_With_PS5_Controller_Gain`, our case: Windows
//! audio to the controller) and +20 dB on the PS5 (`Haptics_PS5_Gain`); the
//! Xbox build applies neither. The default is +8 dB: in play the group peaks
//! around -5 dBFS, so +14 clips the loudest events, and +8 felt right on a
//! wired pad. `HUSTLER_HAPTICS_GAIN_DB` overrides it.
//!
//! Over Bluetooth, which has no audio endpoint, the actuators get 3 kHz samples in HID report 0x32 instead ([`bluetooth_samples`],
//! low-passed by [`crate::band`]), when no 4-channel USB endpoint is there. While that stream runs the pad's output reports leave its
//! rumble-emulation bits clear ([`crate::playstation::haptics_mode_report`]) and the motors the title asks for play here as a low hum.
//! `LARP_DS_BT_HAPTICS=0` keeps a Bluetooth pad on rumble emulation. A USB pad is played as before. From larpcity/larp (after
//! larp-more-better v0.8.1 via tequila v0.6.0 034536b, by Ememas07; GPL-3.0).

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::{Condvar, Mutex};

use crate::playstation;

/// The mixer's per-group output step (title offset) and its first 17 bytes
/// (`push rsi; push rdi; push rbx; sub rsp, 0xa0; mov rsi, [rcx+0x7b0]`, all
/// position independent).
const OUTPUT_STEP: usize = 0x4e5_9960;
const OUTPUT_PROLOGUE: [u8; 17] = [
    0x56, 0x57, 0x53, 0x48, 0x81, 0xec, 0xa0, 0x00, 0x00, 0x00, 0x48, 0x8b, 0xb1, 0xb0, 0x07, 0x00,
    0x00,
];
/// The mix group manager (a pointer, title offset) and the `PadHaptics`
/// group's index (u16, a field of the audio engine object at 0x14aa31d00).
const MANAGER: usize = 0xa92_4088;
const PAD_HAPTICS_ID: usize = 0xaa3_6944;
/// In the manager: group count (u32) and the groups (pointer).
const GROUP_COUNT: usize = 0x14;
const GROUPS: usize = 0x18;
const GROUP_SIZE: usize = 0x820;
/// In a group: channel buffer pointers, channel count.
const GROUP_BUFFERS: usize = 0x670;
const GROUP_CHANNELS: usize = 0x7d0;

/// Samples per channel in a mixer frame.
const FRAME: usize = 256;
/// The mixer's and the controller's rate.
const RATE: u32 = 48_000;
/// Ring capacity in stereo frames (~85 ms); older audio is dropped beyond it.
const RING: usize = 4096;
/// Most frames kept waiting for the player (~43 ms).
const BACKLOG: usize = 2048;
const DEFAULT_GAIN_DB: f32 = 8.0;

static IMAGE: AtomicUsize = AtomicUsize::new(0);
static TRAMPOLINE: AtomicUsize = AtomicUsize::new(0);
static HOOKED: AtomicBool = AtomicBool::new(false);
static PLAYER_STARTED: AtomicBool = AtomicBool::new(false);
static ACTIVE: AtomicBool = AtomicBool::new(false);
static STOPPING: AtomicBool = AtomicBool::new(false);
/// Linear gain, as f32 bits.
static GAIN: AtomicU32 = AtomicU32::new(0);
/// Whether report 0x32 streams to a Bluetooth DualSense now.
static BLUETOOTH_STREAMING: AtomicBool = AtomicBool::new(false);
/// The motor speeds' high bytes (heavy << 8 | light) a streaming Bluetooth pad is asked for.
static MOTORS: AtomicU32 = AtomicU32::new(0);

/// Whether haptics stream to a Bluetooth DualSense now: its output reports must then leave the rumble-emulation bits clear.
pub(super) fn bluetooth_streaming() -> bool {
    BLUETOOTH_STREAMING.load(Ordering::Acquire)
}

/// The motor speeds (heavy, light) the title asks of a streaming Bluetooth DualSense, played as a hum.
pub(super) fn set_motors((heavy, light): (u16, u16)) {
    MOTORS.store(u32::from(heavy >> 8) << 8 | u32::from(light >> 8), Ordering::Relaxed);
}

fn motors() -> (f32, f32) {
    let m = MOTORS.load(Ordering::Relaxed);
    (f32::from((m >> 8) as u8) / 255.0, f32::from(m as u8) / 255.0)
}

/// `LARP_DS_BT_HAPTICS` (default on): `0`/`off` keeps a Bluetooth DualSense on rumble emulation (no report 0x32 stream).
fn bluetooth_wanted(raw: Option<&str>) -> bool {
    !raw.map(str::trim).is_some_and(|v| ["0", "off", "false", "no"].iter().any(|off| v.eq_ignore_ascii_case(off)))
}

/// The motors' hum on the actuators, for a pad in haptics mode.
#[derive(Default)]
struct Hum {
    t: u32,
}

impl Hum {
    const HEAVY_HZ: f32 = 60.0;
    const LIGHT_HZ: f32 = 160.0;
    const LEVEL: f32 = 0.5;

    fn add(&mut self, frames: &mut [[f32; 2]], (heavy, light): (f32, f32), scale: f32) -> bool {
        if heavy == 0.0 && light == 0.0 {
            self.t = 0;
            return false;
        }
        let step = std::f32::consts::TAU / RATE as f32;
        for frame in frames {
            let t = self.t as f32 * step;
            frame[0] += heavy * Self::LEVEL * scale * (Self::HEAVY_HZ * t).sin();
            frame[1] += light * Self::LEVEL * scale * (Self::LIGHT_HZ * t).sin();
            self.t = (self.t + 1) % (RATE / 20);
        }
        true
    }
}

/// 48 kHz frames per 3 kHz sample, and the frames of one report.
const BT_STEP: usize = 16;
const BT_BLOCK: usize = BT_STEP * playstation::HAPTICS_SAMPLES / 2;

/// One report's samples: every 16th frame of the low-passed stream, as signed bytes.
fn bluetooth_samples(band: &mut crate::band::Band, frames: &[[f32; 2]; BT_BLOCK], gain: f32) -> [i8; playstation::HAPTICS_SAMPLES] {
    let mut out = [0i8; playstation::HAPTICS_SAMPLES];
    for (chunk, pair) in frames.chunks_exact(BT_STEP).zip(out.chunks_exact_mut(2)) {
        let mut last = [0.0; 2];
        for frame in chunk {
            last = band.push([frame[0] * gain, frame[1] * gain]);
        }
        for (sample, value) in pair.iter_mut().zip(last) {
            *sample = (value * 127.0).round() as i8;
        }
    }
    out
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HapticsSetting {
    Off,
    Auto,
    ForceOn,
}

fn parse_haptics_setting(raw: Option<&str>) -> HapticsSetting {
    let Some(val) = raw.map(str::trim) else {
        return HapticsSetting::Auto;
    };
    if val.is_empty() {
        return HapticsSetting::Auto;
    }
    if val == "0"
        || val.eq_ignore_ascii_case("off")
        || val.eq_ignore_ascii_case("false")
        || val.eq_ignore_ascii_case("no")
    {
        return HapticsSetting::Off;
    }
    if val == "1"
        || val.eq_ignore_ascii_case("on")
        || val.eq_ignore_ascii_case("true")
        || val.eq_ignore_ascii_case("yes")
    {
        return HapticsSetting::ForceOn;
    }
    HapticsSetting::Auto
}

/// Stereo frames from the mixer to the player.
struct Ring {
    data: Box<[[f32; 2]]>,
    start: usize,
    len: usize,
}

impl Ring {
    fn new(capacity: usize) -> Self {
        Self {
            data: vec![[0.0; 2]; capacity].into_boxed_slice(),
            start: 0,
            len: 0,
        }
    }

    fn push(&mut self, left: &[f32], right: &[f32]) {
        let cap = self.data.len();
        for (&l, &r) in left.iter().zip(right) {
            if self.len == cap {
                self.start = (self.start + 1) % cap;
                self.len -= 1;
            }
            self.data[(self.start + self.len) % cap] = [l, r];
            self.len += 1;
        }
    }

    /// Takes up to `out.len()` frames; returns how many.
    fn pop_into(&mut self, out: &mut [[f32; 2]]) -> usize {
        let n = out.len().min(self.len);
        let cap = self.data.len();
        for (i, o) in out[..n].iter_mut().enumerate() {
            *o = self.data[(self.start + i) % cap];
        }
        self.start = (self.start + n) % cap;
        self.len -= n;
        n
    }

    /// Drops the oldest frames beyond `max`, so latency stays bounded when
    /// the mixer runs a little faster than the controller.
    fn trim(&mut self, max: usize) {
        if self.len > max {
            let extra = self.len - max;
            self.start = (self.start + extra) % self.data.len();
            self.len = max;
        }
    }

    fn clear(&mut self) {
        self.start = 0;
        self.len = 0;
    }
}

static RING_STATE: Mutex<Option<Ring>> = Mutex::new(None);

fn lock() -> std::sync::MutexGuard<'static, Option<Ring>> {
    RING_STATE.lock().unwrap_or_else(|e| e.into_inner())
}

/// csr: the `Pad` group's frames for the pad's speaker (`crate::speaker`, larp's).
static SPEAKER_RING: Mutex<Option<Ring>> = Mutex::new(None);

fn lock_speaker() -> std::sync::MutexGuard<'static, Option<Ring>> {
    SPEAKER_RING.lock().unwrap_or_else(|e| e.into_inner())
}

/// Writes `frames` (stereo, before gain) into `out`, an interleaved buffer of
/// `channels` channels, on channels 3 and 4, and `speaker` (csr: the pad's
/// speaker, larp's) on 1 and 2; every other channel, and either pair past its
/// frames, is zero.
fn interleave(frames: &[[f32; 2]], speaker: &[[f32; 2]], gain: f32, speaker_gain: f32, channels: usize, out: &mut [f32]) {
    out.fill(0.0);
    if channels < 4 {
        return;
    }
    for (frame, o) in speaker.iter().zip(out.chunks_exact_mut(channels)) {
        o[0] = (frame[0] * speaker_gain).clamp(-1.0, 1.0);
        o[1] = (frame[1] * speaker_gain).clamp(-1.0, 1.0);
    }
    for (frame, o) in frames.iter().zip(out.chunks_exact_mut(channels)) {
        o[2] = (frame[0] * gain).clamp(-1.0, 1.0);
        o[3] = (frame[1] * gain).clamp(-1.0, 1.0);
    }
}

/// The actuator gain's range in dB.
const GAIN_DB_RANGE: std::ops::RangeInclusive<f32> = -24.0..=24.0;

/// The linear actuator gain for `db`, clamped to [`GAIN_DB_RANGE`]; `None`
/// for NaN or an infinity.
fn linear_gain(db: f32) -> Option<f32> {
    db.is_finite().then(|| 10f32.powf(db.clamp(*GAIN_DB_RANGE.start(), *GAIN_DB_RANGE.end()) / 20.0))
}

/// How much louder the actuators are from now on than the game's own mix, in dB.
pub fn set_gain_db(db: f32) {
    if let Some(gain) = linear_gain(db) {
        GAIN.store(gain.to_bits(), Ordering::Relaxed);
    }
}

/// The start gain from `HUSTLER_HAPTICS_GAIN_DB`'s text: [`DEFAULT_GAIN_DB`]
/// when it is unset or not a number, and clamped, so a
/// value such as `40` cannot turn every effect into a clipped full-strength
/// buzz.
fn gain_from_text(text: Option<&str>) -> f32 {
    let db = text.and_then(|v| v.trim().parse::<f32>().ok()).filter(|db| db.is_finite());
    if let Some(db) = db.filter(|db| !GAIN_DB_RANGE.contains(db)) {
        tracing::warn!(db, "HUSTLER_HAPTICS_GAIN_DB is outside -24..+24 dB; clamped");
    }
    db.and_then(linear_gain).unwrap_or_else(|| 10f32.powf(DEFAULT_GAIN_DB / 20.0))
}

fn gain_from_env() -> f32 {
    gain_from_text(std::env::var("HUSTLER_HAPTICS_GAIN_DB").ok().as_deref())
}

/// The `PadHaptics` group, once the title has made it.
///
/// # Safety
/// The title's image is mapped at `base`.
unsafe fn pad_haptics_group(base: usize) -> Option<usize> {
    // SAFETY: globals of the mapped image; the manager and its groups are the
    // title's, alive while its mixer runs.
    unsafe {
        let manager = std::ptr::read_volatile((base + MANAGER) as *const usize);
        if manager == 0 {
            return None;
        }
        let id = std::ptr::read_volatile((base + PAD_HAPTICS_ID) as *const u16);
        let count = std::ptr::read_volatile((manager + GROUP_COUNT) as *const u32);
        let groups = std::ptr::read_volatile((manager + GROUPS) as *const usize);
        (id != 0xffff && u32::from(id) < count && groups != 0)
            .then(|| groups + usize::from(id) * GROUP_SIZE)
    }
}

/// In front of the mixer's per-group output step.
unsafe extern "system" fn output_step(group: usize) -> usize {
    let feedback = crate::Feedback::current();
    if feedback.enabled() && ACTIVE.load(Ordering::Relaxed) && crate::frame::focused() {
        let base = IMAGE.load(Ordering::Relaxed);
        // SAFETY: the title's group, on its mixer thread, after the frame's mix and effects.
        unsafe {
            if pad_haptics_group(base) == Some(group) {
                take(group, feedback);
            }
        }
    }
    // csr: the pad's speaker (`crate::speaker`): the `Pad` group the speaker's patches made, while it plays there.
    if ACTIVE.load(Ordering::Relaxed) && group != 0 && crate::speaker::pad_group() == group && crate::speaker::ready() {
        // SAFETY: as above, the title's `Pad` group.
        unsafe { take_speaker(group) };
    }
    let original = TRAMPOLINE.load(Ordering::Relaxed);
    // SAFETY: our trampoline executes the displaced prologue and jumps back.
    unsafe { std::mem::transmute::<usize, unsafe extern "system" fn(usize) -> usize>(original)(group) }
}

/// Copies the group's frame into the ring.
///
/// # Safety
/// `group` is the title's `PadHaptics` group, during its output step.
unsafe fn take(group: usize, feedback: crate::Feedback) {
    // SAFETY: fields of the title's group; its buffers hold FRAME floats each.
    unsafe {
        let channels = std::ptr::read_volatile((group + GROUP_CHANNELS) as *const u32) as usize;
        let buffers = (group + GROUP_BUFFERS) as *const *const f32;
        if channels == 0 {
            return;
        }
        let left = *buffers;
        let right = if channels >= 2 { *buffers.add(1) } else { left };
        if left.is_null() || right.is_null() {
            return;
        }
        let left = std::slice::from_raw_parts(left, FRAME);
        let right = std::slice::from_raw_parts(right, FRAME);
        if let Some(ring) = lock().as_mut()
            && feedback.allows()
        {
            ring.push(left, right);
        }
    }
}

/// Copies the `Pad` group's first channel (the pad's speaker is mono) into
/// the speaker ring, on both of its channels (csr; larp's `take_speaker`).
///
/// # Safety
/// `group` is the title's `Pad` group, during its output step.
unsafe fn take_speaker(group: usize) {
    // SAFETY: fields of the title's group; its buffers hold FRAME floats each.
    unsafe {
        let channels = std::ptr::read_volatile((group + GROUP_CHANNELS) as *const u32);
        if channels == 0 {
            return;
        }
        let first = std::ptr::read_volatile((group + GROUP_BUFFERS) as *const *const f32);
        if first.is_null() {
            return;
        }
        let mono = std::slice::from_raw_parts(first, FRAME);
        if let Some(ring) = lock_speaker().as_mut() {
            ring.push(mono, mono);
        }
    }
}

/// Whether the mixer's frames are being taken (the player started): the
/// speaker's sounds go to the pad only then (csr; larp's `capturing`).
pub(super) fn capturing() -> bool {
    ACTIVE.load(Ordering::Acquire)
}

/// Whether the mixer's output step is hooked (the speaker's patches need it).
pub(super) fn is_hooked() -> bool {
    HOOKED.load(Ordering::Acquire)
}

/// Starts the WASAPI player thread and enables ring capture once (at startup
/// when a PlayStation pad is present or `HUSTLER_DS_HAPTICS=1`, or later when a
/// PlayStation pad connects after launch).
fn start_player() {
    if STOPPING.load(Ordering::Acquire) || PLAYER_STARTED.swap(true, Ordering::AcqRel) {
        return;
    }
    *lock() = Some(Ring::new(RING));
    *lock_speaker() = Some(Ring::new(RING));
    ACTIVE.store(true, Ordering::Release);
    if let Err(e) = std::thread::Builder::new()
        .name("input: haptics".into())
        .spawn(player::run)
    {
        ACTIVE.store(false, Ordering::Release);
        PLAYER_STARTED.store(false, Ordering::Release);
        tracing::warn!(error = %e, "haptics: the player thread did not start");
        return;
    }
    tracing::info!(
        gain_db = format_args!(
            "{:.1}",
            20.0 * f32::from_bits(GAIN.load(Ordering::Relaxed)).log10()
        ),
        "haptics: the PadHaptics submix goes to the DualSense's actuators (HUSTLER_DS_HAPTICS, HUSTLER_HAPTICS_GAIN_DB)"
    );
}

static WAKE_SEQ: Mutex<u64> = Mutex::new(0);
static WAKE: Condvar = Condvar::new();

fn wake_seq() -> u64 {
    *WAKE_SEQ
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn wake_player() {
    let mut seq = WAKE_SEQ
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    *seq = seq.wrapping_add(1);
    WAKE.notify_all();
}

fn wait_for_retry(since_seq: u64, timeout: std::time::Duration) {
    let guard = WAKE_SEQ
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let _ = WAKE.wait_timeout_while(guard, timeout, |seq| {
        *seq == since_seq && !STOPPING.load(Ordering::Acquire)
    });
}

/// Called by [`playstation`] when a PlayStation pad connects after
/// launch so USB PadHaptics starts automatically even if the pad was asleep or
/// unplugged at startup, and wakes an already-running player thread immediately
/// on USB replug instead of waiting out the 3-second retry sleep.
pub(super) fn on_playstation_connected() {
    if HOOKED.load(Ordering::Acquire) && !STOPPING.load(Ordering::Acquire) {
        start_player();
        wake_player();
    }
}

/// Drop mixed audio without tearing down the controller or overriding the
/// user's choice of haptics backend.
pub(super) fn clear_pending() {
    if let Some(ring) = lock().as_mut() {
        ring.clear();
    }
    if let Some(ring) = lock_speaker().as_mut() {
        ring.clear();
    }
}

/// Stops ring capture and signals the WASAPI player thread to stop on exit.
/// Safe and idempotent when called repeatedly or when haptics was never started.
pub(super) fn stop() {
    STOPPING.store(true, Ordering::Release);
    ACTIVE.store(false, Ordering::Release);
    crate::speaker::set_playing(false);
    clear_pending();
    wake_player();
}

#[cfg(test)]
pub(super) fn player_started_for_test() -> bool {
    PLAYER_STARTED.load(Ordering::Acquire)
}

#[cfg(test)]
pub(super) fn reset_for_test() {
    STOPPING.store(false, Ordering::Release);
    ACTIVE.store(false, Ordering::Release);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HookDisabledBy {
    Haptics,
    DualSense,
}

// Only Auto consults the HID setting. Explicit haptics can use USB audio
// independently of HID.
fn hook_disabled_by(
    setting: HapticsSetting,
    mode: impl FnOnce() -> playstation::Mode,
) -> Option<HookDisabledBy> {
    match setting {
        HapticsSetting::Off => Some(HookDisabledBy::Haptics),
        HapticsSetting::Auto if mode() == playstation::Mode::Off => {
            Some(HookDisabledBy::DualSense)
        }
        HapticsSetting::Auto | HapticsSetting::ForceOn => None,
    }
}

/// Puts the hook in front of the mixer's output step and starts the player
/// when enabled (on by default when a PlayStation controller is detected or
/// connects later; `HUSTLER_DS_HAPTICS=0` disables it).
///
/// # Safety
/// `base` is where the title's image is mapped, and nothing of it runs yet.
pub(super) unsafe fn install(base: usize) {
    let setting = parse_haptics_setting(std::env::var("HUSTLER_DS_HAPTICS").ok().as_deref());
    match hook_disabled_by(setting, playstation::mode) {
        Some(HookDisabledBy::Haptics) => {
            tracing::debug!("haptics: disabled by HUSTLER_DS_HAPTICS=0");
            return;
        }
        Some(HookDisabledBy::DualSense) => {
            tracing::debug!("haptics: skipped because HUSTLER_DUALSENSE=0");
            return;
        }
        None => {}
    }
    GAIN.store(gain_from_env().to_bits(), Ordering::Relaxed);
    IMAGE.store(base, Ordering::Relaxed);
    let ours: unsafe extern "system" fn(usize) -> usize = output_step;
    // SAFETY: whole instructions of a function in mapped code, none relative; the hook has its signature.
    let placed = unsafe { csr_loader::detour(base + OUTPUT_STEP, &OUTPUT_PROLOGUE, &[], ours as usize, &TRAMPOLINE) };
    if let Err(error) = placed {
        tracing::warn!(%error, "haptics: none, the mixer's output step is not as expected");
        return;
    }
    HOOKED.store(true, Ordering::Release);
    if setting == HapticsSetting::ForceOn || playstation::present() {
        start_player();
    } else {
        tracing::info!(
            "haptics: mixer hook ready in standby (will start automatically when a PlayStation pad connects; HUSTLER_DS_HAPTICS=0 disables)"
        );
    }
}

/// Plays the ring on the controller's audio endpoint.
mod player {
    use super::{
        ACTIVE, BACKLOG, BLUETOOTH_STREAMING, BT_BLOCK, GAIN, Hum, RATE, STOPPING, bluetooth_samples, bluetooth_wanted, interleave, lock,
        lock_speaker, motors,
    };
    use crate::band::Band;
    use crate::playstation::{BluetoothHaptics, haptics_report};
    use std::time::Instant;
    use crate::Feedback;
    use std::sync::atomic::Ordering;
    use std::time::Duration;

    use windows::Win32::Foundation::PROPERTYKEY;
    use windows::Win32::Media::Audio::{
        AUDCLNT_SHAREMODE_SHARED, DEVICE_STATE_ACTIVE, IAudioClient, IAudioRenderClient, IMMDevice,
        IMMDeviceEnumerator, MMDeviceEnumerator, eRender,
    };
    use windows::Win32::System::Com::StructuredStorage::PropVariantClear;
    use windows::Win32::System::Com::{
        CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
        STGM_READ,
    };
    use windows::Win32::System::Variant::VT_LPWSTR;
    use windows::core::GUID;

    /// `PKEY_Device_FriendlyName`.
    const FRIENDLY_NAME: PROPERTYKEY = PROPERTYKEY {
        fmtid: GUID::from_u128(0xa45c254e_df1c_4efd_8020_67d146a850e0),
        pid: 14,
    };
    /// Buffer asked of WASAPI and how full we keep it (100 ns units / frames).
    const BUFFER_HNS: i64 = 400_000;
    const TARGET_FRAMES: u32 = RATE / 1000 * 25;
    /// `WAVE_FORMAT_IEEE_FLOAT` and `WAVE_FORMAT_EXTENSIBLE`.
    const FLOAT_TAG: u16 = 3;
    const EXTENSIBLE_TAG: u16 = 0xfffe;
    /// `KSDATAFORMAT_SUBTYPE_IEEE_FLOAT`.
    const FLOAT_SUBTYPE: GUID = GUID::from_u128(0x00000003_0000_0010_8000_00aa00389b71);

    pub fn run() {
        // SAFETY: COM on this thread of ours.
        if let Err(e) = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.ok() {
            tracing::warn!(error = %e, "haptics: no COM; not played");
            return;
        }
        let mut announced = false;
        while !STOPPING.load(Ordering::Acquire) {
            let before_probe = super::wake_seq();
            // SAFETY: COM calls with parameters built here.
            match unsafe { find() } {
                Ok(Some((device, name))) => {
                    announced = false;
                    // SAFETY: as above.
                    let played = unsafe { play(&device, &name) };
                    // csr: the speaker's sounds back to the main output at once.
                    crate::speaker::set_playing(false);
                    if let Err(e) = played
                        && !STOPPING.load(Ordering::Acquire)
                    {
                        tracing::warn!(error = %e, "haptics: playback stopped; looking for the controller again");
                    }
                }
                Ok(None) => {
                    let link = bluetooth_wanted(std::env::var("LARP_DS_BT_HAPTICS").ok().as_deref()).then(BluetoothHaptics::open).flatten();
                    if let Some(link) = link {
                        announced = false;
                        play_bluetooth(&link);
                    } else if !announced {
                        tracing::warn!(
                            "haptics: no 4-channel DualSense audio endpoint and no Bluetooth DualSense; looking again every few seconds"
                        );
                        announced = true;
                    }
                }
                Err(e) => tracing::warn!(error = %e, "haptics: could not list audio endpoints"),
            }
            if let Some(ring) = lock().as_mut() {
                ring.clear();
            }
            if STOPPING.load(Ordering::Acquire) {
                break;
            }
            super::wait_for_retry(before_probe, Duration::from_secs(3));
        }
    }

    /// Streams the ring to a Bluetooth DualSense's actuators in report 0x32, 32 stereo frames at 3 kHz each (every 10.7 ms), until the pad
    /// goes, it stops taking reports, or the program stops.
    fn play_bluetooth(link: &BluetoothHaptics) {
        const PERIOD: Duration = Duration::from_nanos(1_000_000_000 * BT_BLOCK as u64 / RATE as u64);
        const FAILED_MAX: u32 = 20;
        let mut band = Band::new();
        let mut hum = Hum::default();
        let mut frames = [[0f32; 2]; BT_BLOCK];
        let (mut counter, mut failed, mut ticks) = (0u8, 0u32, 0u32);
        let mut flowing = false;
        let mut next = Instant::now();
        tracing::info!("haptics: playing on the Bluetooth DualSense's actuators (report 0x32; LARP_DS_BT_HAPTICS=0 turns this off)");
        while failed < FAILED_MAX && !STOPPING.load(Ordering::Acquire) {
            let now = Instant::now();
            if next > now {
                std::thread::sleep(next - now);
            } else if now - next > PERIOD * 4 {
                next = now;
            }
            next += PERIOD;
            ticks = ticks.wrapping_add(1);
            if ticks % 100 == 0 && !link.connected() {
                break;
            }
            // The mixer hook not capturing: the pad back on rumble emulation.
            let enabled = ACTIVE.load(Ordering::Acquire);
            BLUETOOTH_STREAMING.store(enabled, Ordering::Release);
            if !enabled {
                if let Some(ring) = lock().as_mut() {
                    ring.clear();
                }
                continue;
            }
            let got = {
                let mut guard = lock();
                let Some(ring) = guard.as_mut() else {
                    break;
                };
                ring.trim(BACKLOG);
                flowing = ring.len >= if flowing { 1 } else { BT_BLOCK * 3 / 2 };
                if flowing { ring.pop_into(&mut frames) } else { 0 }
            };
            frames[got..].fill([0.0; 2]);
            let gain = f32::from_bits(GAIN.load(Ordering::Relaxed));
            hum.add(&mut frames, motors(), 1.0 / gain.max(f32::MIN_POSITIVE));
            let samples = bluetooth_samples(&mut band, &frames, gain);
            failed = if link.send(&haptics_report(counter, &samples, link.length())) { 0 } else { failed + 1 };
            counter = counter.wrapping_add(1);
        }
        BLUETOOTH_STREAMING.store(false, Ordering::Release);
        if failed >= FAILED_MAX {
            tracing::warn!("haptics: the Bluetooth DualSense stopped taking haptics reports");
        }
    }

    /// Whether an endpoint name is the controller's.
    pub(super) fn is_dualsense(name: &str) -> bool {
        name.contains("DualSense") || name.contains("Wireless Controller")
    }

    /// Picks the first matching DualSense candidate whose probed channel count
    /// is 4, skipping non-DualSense endpoints and any candidate whose probe
    /// fails (e.g. a stale or asleep Bluetooth "Wireless Controller" endpoint).
    pub(super) fn select_endpoint<D, E, I, F>(candidates: I, mut probe_channels: F) -> Option<(D, String)>
    where
        I: IntoIterator<Item = (D, String)>,
        F: FnMut(&D, &str) -> Result<u16, E>,
        E: std::fmt::Display,
    {
        for (device, name) in candidates {
            if !is_dualsense(&name) {
                continue;
            }
            match probe_channels(&device, &name) {
                Ok(4) => return Some((device, name)),
                Ok(channels) => {
                    tracing::debug!(name, channels, "haptics: skipping non-4-channel controller endpoint");
                }
                Err(error) => {
                    tracing::debug!(name, %error, "haptics: skipping unavailable controller endpoint");
                }
            }
        }
        None
    }

    /// The controller's endpoint: a render endpoint by its name, with 4 channels.
    unsafe fn find() -> windows::core::Result<Option<(IMMDevice, String)>> {
        // SAFETY: COM calls with parameters built here; the property and the
        // mix format are read, then freed.
        unsafe {
            let devices: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let list = devices.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
            let count = list.GetCount()?;
            let mut candidates = Vec::with_capacity(count as usize);
            for i in 0..count {
                let Ok(device) = list.Item(i) else {
                    continue;
                };
                let Ok(store) = device.OpenPropertyStore(STGM_READ) else {
                    continue;
                };
                let Ok(mut value) = store.GetValue(&FRIENDLY_NAME) else {
                    continue;
                };
                let inner = &value.Anonymous.Anonymous;
                let name = if inner.vt == VT_LPWSTR && !inner.Anonymous.pwszVal.is_null() {
                    inner.Anonymous.pwszVal.to_string().unwrap_or_default()
                } else {
                    String::new()
                };
                let _ = PropVariantClear(&mut value);
                candidates.push((device, name));
            }
            Ok(select_endpoint(candidates, |device, _| {
                let client: IAudioClient = device.Activate(CLSCTX_ALL, None)?;
                let format = client.GetMixFormat()?;
                if format.is_null() {
                    return Ok(0);
                }
                let channels = (*format).nChannels;
                CoTaskMemFree(Some(format as *const _));
                Ok::<u16, windows::core::Error>(channels)
            }))
        }
    }

    unsafe fn play(device: &IMMDevice, name: &str) -> windows::core::Result<()> {
        // SAFETY: COM calls with parameters built here; the render buffer is
        // written only between `GetBuffer` and `ReleaseBuffer`.
        unsafe {
            let client: IAudioClient = device.Activate(CLSCTX_ALL, None)?;
            let format = client.GetMixFormat()?;
            if format.is_null() {
                tracing::warn!(name, "haptics: controller returned null mix format; retrying");
                return Ok(());
            }
            let f = *format;
            let float = f.wFormatTag == FLOAT_TAG
                || (f.wFormatTag == EXTENSIBLE_TAG && f.cbSize >= 22 && {
                    // WAVEFORMATEXTENSIBLE: SubFormat after the 18-byte header and 6 more bytes.
                    let sub = (format as *const u8)
                        .add(24)
                        .cast::<GUID>()
                        .read_unaligned();
                    sub == FLOAT_SUBTYPE
                });
            let channels = usize::from(f.nChannels);
            let rate = f.nSamplesPerSec;
            let bits = f.wBitsPerSample;
            let result =
                client.Initialize(AUDCLNT_SHAREMODE_SHARED, 0, BUFFER_HNS, 0, format, None);
            CoTaskMemFree(Some(format as *const _));
            result?;
            if !(float && bits == 32 || !float && bits == 16) {
                tracing::warn!(
                    bits,
                    float,
                    "haptics: the controller's mix format is not 32-bit float or 16-bit; not played"
                );
                return Ok(());
            }
            if rate != RATE {
                tracing::warn!(
                    rate,
                    "haptics: the controller's rate is not 48 kHz; haptics will play off pitch"
                );
            }
            let size = client.GetBufferSize()?;
            let render: IAudioRenderClient = client.GetService()?;
            client.Start()?;
            crate::speaker::set_playing(true);
            let mut applied = Feedback::default();
            tracing::info!(
                name,
                channels,
                rate,
                bits,
                buffer = size,
                "haptics: playing on the controller's channels 3 and 4 (its speaker on 1 and 2 when that is on)"
            );
            let target = TARGET_FRAMES.min(size);
            let mut frames = vec![[0f32; 2]; size as usize];
            let mut speaker_frames = vec![[0f32; 2]; size as usize];
            let mut mixed = vec![0f32; size as usize * channels];
            while !STOPPING.load(Ordering::Acquire) {
                std::thread::sleep(Duration::from_millis(3));
                if STOPPING.load(Ordering::Acquire) {
                    break;
                }
                // Reset the dedicated controller stream to discard samples
                // already submitted to WASAPI, including a fast mute/unmute.
                let now = Feedback::current();
                if now != applied {
                    if applied.enabled() {
                        client.Stop()?;
                        client.Reset()?;
                    }
                    if now.enabled() {
                        client.Start()?;
                    }
                    applied = now;
                }
                if !applied.enabled() {
                    continue;
                }
                let padding = client.GetCurrentPadding()?;
                if padding >= target {
                    continue;
                }
                let want = (target - padding) as usize;
                let got = {
                    let mut guard = lock();
                    let Some(ring) = guard.as_mut() else {
                        return Ok(());
                    };
                    ring.trim(BACKLOG);
                    ring.pop_into(&mut frames[..want])
                };
                let got_haptics = if applied.allows() { got } else { 0 };
                let got_speaker = lock_speaker().as_mut().map_or(0, |ring| {
                    ring.trim(BACKLOG);
                    ring.pop_into(&mut speaker_frames[..want])
                });
                let got = got_haptics.max(got_speaker);
                // Nothing to play: let the endpoint run dry (it plays silence)
                // rather than add latency ahead of the next haptic sound.
                if got > 0 {
                    let data = render.GetBuffer(got as u32)?;
                    let gain = f32::from_bits(GAIN.load(Ordering::Relaxed)) * crate::vibration::haptics_scale();
                    let out = &mut mixed[..got * channels];
                    interleave(&frames[..got_haptics], &speaker_frames[..got_speaker], gain, crate::speaker::gain(), channels, out);
                    if float {
                        std::ptr::copy_nonoverlapping(out.as_ptr(), data.cast::<f32>(), out.len());
                    } else {
                        let data = std::slice::from_raw_parts_mut(data.cast::<i16>(), out.len());
                        for (d, &s) in data.iter_mut().zip(out.iter()) {
                            *d = (s * 32767.0) as i16;
                        }
                    }
                    render.ReleaseBuffer(got as u32, 0)?;
                }
            }
            let _ = client.Stop();
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_motors_hum_on_the_actuators_only_while_they_run() {
        let mut hum = Hum::default();
        let mut frames = [[0.0f32; 2]; 480];
        assert!(!hum.add(&mut frames, (0.0, 0.0), 1.0));
        assert!(frames.iter().all(|f| *f == [0.0, 0.0]));
        assert!(hum.add(&mut frames, (1.0, 0.0), 0.5));
        let peak = |c: usize| frames.iter().fold(0f32, |m, f| m.max(f[c].abs()));
        assert!((peak(0) - Hum::LEVEL * 0.5).abs() < 0.01);
        assert_eq!(peak(1), 0.0);
        assert!(!hum.add(&mut frames, (0.0, 0.0), 1.0));
        assert_eq!(hum.t, 0);
    }

    #[test]
    fn set_motors_keeps_the_high_bytes_heavy_first() {
        set_motors((0xFF00, 0x8000));
        let (heavy, light) = motors();
        assert_eq!(heavy, 1.0);
        assert!((light - 128.0 / 255.0).abs() < 1e-6);
        set_motors((0, 0));
        assert_eq!(motors(), (0.0, 0.0));
    }

    #[test]
    fn bluetooth_samples_are_band_limited_signed_bytes_every_sixteenth_frame() {
        let mut band = crate::band::Band::new();
        let quiet = [[0.0f32; 2]; BT_BLOCK];
        assert_eq!(bluetooth_samples(&mut band, &quiet, 4.0), [0; playstation::HAPTICS_SAMPLES]);
        let loud = [[1.0f32, -1.0]; BT_BLOCK];
        let mut last = [0i8; playstation::HAPTICS_SAMPLES];
        for _ in 0..4 {
            last = bluetooth_samples(&mut band, &loud, 1.0);
        }
        assert!(last.chunks_exact(2).all(|pair| pair[0] >= 126 && pair[1] <= -126));
        assert_eq!(BT_BLOCK, 512);
    }

    #[test]
    fn bluetooth_haptics_are_on_unless_turned_off() {
        assert!(bluetooth_wanted(None) && bluetooth_wanted(Some("1")) && bluetooth_wanted(Some("")));
        for off in ["0", " off ", "FALSE", "no"] {
            assert!(!bluetooth_wanted(Some(off)), "{off:?}");
        }
    }

    #[test]
    fn title_slider_mutes_all_feedback_and_discards_pending_data() {
        use crate::Feedback;
        use crate::feedback::set_strength as apply;

        // The settings, the audio ring and the triggers' gate are the process's. This opens no pad.
        if !crate::alone(concat!(module_path!(), "::title_slider_mutes_all_feedback_and_discards_pending_data"), &[("HUSTLER_DS_TRIGGERS", &"1")]) {
            return;
        }

        apply(10);
        let original = Feedback::current();
        let motors = original.motors(10, 20);
        assert_eq!(motors.speeds(), (10, 20));
        let mut ring = Ring::new(8);
        ring.push(&[1.0], &[1.0]);
        *lock() = Some(ring);
        let active = playstation::Triggers { left: [0x21; 11], right: [0; 11] };
        playstation::keep(original, active);
        assert_eq!(playstation::triggers(), active);

        apply(0);
        assert_eq!(motors.speeds(), (0, 0));
        assert_eq!(lock().as_ref().unwrap().len, 0);
        assert_eq!(playstation::triggers(), playstation::Triggers::default());
        playstation::keep(Feedback::current(), active);
        apply(1);
        // A late event from before the mute must also stay silent.
        playstation::keep(original, active);
        assert_eq!(playstation::triggers(), playstation::Triggers::default());
        assert_eq!(motors.speeds(), (0, 0));
        let resumed = Feedback::current();
        assert_eq!(resumed.motors(10, 20).speeds(), (10, 20));
        playstation::keep(resumed, active);
        assert_eq!(playstation::triggers(), active);
    }

    #[test]
    fn ring_keeps_order_and_drops_oldest() {
        let mut r = Ring::new(4);
        r.push(&[1.0, 2.0, 3.0], &[-1.0, -2.0, -3.0]);
        r.push(&[4.0, 5.0], &[-4.0, -5.0]);
        let mut out = [[0.0; 2]; 8];
        assert_eq!(r.pop_into(&mut out), 4);
        assert_eq!(
            out[..4],
            [[2.0, -2.0], [3.0, -3.0], [4.0, -4.0], [5.0, -5.0]]
        );
        assert_eq!(r.pop_into(&mut out), 0);
        r.push(&[1.0, 2.0, 3.0], &[0.0; 3]);
        r.trim(1);
        assert_eq!(r.pop_into(&mut out), 1);
        assert_eq!(out[0], [3.0, 0.0]);
    }

    #[test]
    fn interleaves_on_channels_3_and_4() {
        let mut out = [9.0f32; 8];
        interleave(&[[0.1, -0.2], [0.5, 0.9]], &[], 2.0, 0.0, 4, &mut out);
        assert_eq!(out, [0.0, 0.0, 0.2, -0.4, 0.0, 0.0, 1.0, 1.0]);
        // Fewer than 4 channels: nothing is played.
        let mut out = [9.0f32; 4];
        interleave(&[[0.1, 0.2], [0.3, 0.4]], &[], 1.0, 0.0, 2, &mut out);
        assert_eq!(out, [0.0; 4]);
    }

    /// csr: larp's speaker pair (channels 1 and 2), with its own gain.
    #[test]
    fn the_speaker_goes_on_channels_1_and_2_with_its_own_gain() {
        let mut out = [9.0f32; 8];
        interleave(&[[0.5, 0.5]], &[[0.25, 0.25], [0.5, -0.5]], 1.0, 2.0, 4, &mut out);
        assert_eq!(out, [0.5, 0.5, 0.5, 0.5, 1.0, -1.0, 0.0, 0.0]);
        // The speaker off (gain 0): its pair is silent, the haptics untouched.
        interleave(&[[0.5, 0.5]], &[[0.25, 0.25]], 1.0, 0.0, 4, &mut out);
        assert_eq!(out[..4], [0.0, 0.0, 0.5, 0.5]);
    }

    #[test]
    fn endpoint_names() {
        assert!(player::is_dualsense(
            "Speakers (DualSense Wireless Controller)"
        ));
        assert!(player::is_dualsense("Speakers (Wireless Controller)"));
        assert!(!player::is_dualsense("Speakers (Realtek(R) Audio)"));
    }

    #[test]
    fn endpoint_selection_skips_failing_and_stereo_endpoints_to_reach_usb_4ch() {
        let candidates = vec![
            (0u32, "Speakers (Realtek(R) Audio)".to_owned()),
            (1u32, "Speakers (Wireless Controller)".to_owned()),
            (2u32, "Headset (Wireless Controller)".to_owned()),
            (3u32, "Speakers (DualSense Wireless Controller)".to_owned()),
        ];
        let picked = player::select_endpoint(candidates, |&id, _| match id {
            1 => Err("AUDCLNT_E_DEVICE_INVALIDATED"),
            2 => Ok(2),
            3 => Ok(4),
            other => panic!("non-DualSense endpoint {other} should not be probed"),
        });
        assert_eq!(
            picked,
            Some((3u32, "Speakers (DualSense Wireless Controller)".to_owned()))
        );

        // When every matching candidate fails or is non-4-channel, returns None cleanly.
        let none = player::select_endpoint(
            vec![
                (10u32, "Speakers (Wireless Controller)".to_owned()),
                (11u32, "Headset (DualSense Wireless Controller)".to_owned()),
            ],
            |&id, _| if id == 10 { Err("unavailable") } else { Ok(2) },
        );
        assert_eq!(none, None);
    }

    #[test]
    fn wake_player_interrupts_reconnect_wait_promptly() {
        use std::time::{Duration, Instant};

        let seq = wake_seq();
        let waker = std::thread::spawn(|| {
            std::thread::sleep(Duration::from_millis(20));
            wake_player();
        });
        let started = Instant::now();
        wait_for_retry(seq, Duration::from_secs(3));
        assert!(
            started.elapsed() < Duration::from_millis(500),
            "retry wait should wake promptly on USB reconnect or shutdown"
        );
        waker.join().unwrap();
    }

    #[test]
    fn mixer_hook_respects_haptics_and_dualsense_modes() {
        use playstation::Mode;

        for mode in [Mode::Off, Mode::Auto, Mode::Both, Mode::Native] {
            let blocker = |raw| hook_disabled_by(parse_haptics_setting(raw), || mode);
            assert_eq!(blocker(Some("0")), Some(HookDisabledBy::Haptics));
            assert_eq!(blocker(Some("1")), None);
            for raw in [None, Some("auto")] {
                assert_eq!(
                    blocker(raw),
                    (mode == Mode::Off).then_some(HookDisabledBy::DualSense)
                );
            }
        }
    }

    #[test]
    fn explicit_haptics_skips_dualsense_mode_lookup() {
        let mode = || -> playstation::Mode {
            panic!("only Auto should consult HUSTLER_DUALSENSE")
        };
        assert_eq!(
            hook_disabled_by(HapticsSetting::Off, mode),
            Some(HookDisabledBy::Haptics)
        );
        assert_eq!(hook_disabled_by(HapticsSetting::ForceOn, mode), None);
    }

    #[test]
    fn haptics_env_parser_trims_whitespace() {
        assert_eq!(parse_haptics_setting(None), HapticsSetting::Auto);
        assert_eq!(parse_haptics_setting(Some("")), HapticsSetting::Auto);
        assert_eq!(parse_haptics_setting(Some("   ")), HapticsSetting::Auto);
        assert_eq!(parse_haptics_setting(Some("0")), HapticsSetting::Off);
        // Windows cmd `set HUSTLER_DS_HAPTICS=0 && ...` leaves a trailing space.
        assert_eq!(parse_haptics_setting(Some("0 ")), HapticsSetting::Off);
        assert_eq!(parse_haptics_setting(Some(" off ")), HapticsSetting::Off);
        assert_eq!(parse_haptics_setting(Some("FALSE")), HapticsSetting::Off);
        assert_eq!(parse_haptics_setting(Some("1")), HapticsSetting::ForceOn);
        assert_eq!(parse_haptics_setting(Some("1 ")), HapticsSetting::ForceOn);
        assert_eq!(parse_haptics_setting(Some(" true ")), HapticsSetting::ForceOn);
    }

    #[test]
    fn the_gain_is_clamped() {
        let db = |db: f32| 10f32.powf(db / 20.0);
        let close = |a: f32, b: f32| (a - b).abs() < 1e-4;
        assert!(close(gain_from_text(Some("40")), db(24.0)));
        assert!(close(gain_from_text(Some("-100")), db(-24.0)));
        assert!(close(gain_from_text(Some(" 8 ")), db(8.0)));
        assert!(close(gain_from_text(Some("0")), 1.0));
        for junk in [None, Some(""), Some("x"), Some("NaN"), Some("inf")] {
            assert!(close(gain_from_text(junk), db(DEFAULT_GAIN_DB)), "{junk:?}");
        }
    }
}
