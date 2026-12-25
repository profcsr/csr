//! AMD Radeon Anti-Lag 2 (the row `antilag2`, or `LARP_ANTILAG2=1`, which wins; off by default): AMD's driver (`amdxc64.dll`,
//! `AmdExtD3DCreateInterface`) is asked to hold each game tick right before the engine reads the pads, as late as the card can take the frame.
//!
//! The SDK wants its `Update` right before the input is read: for this engine the start of the tick of the game in play, on its update thread
//! (Reflex's place, [`super::reflex`]'s `ticking`), not the thread that feeds the card, which runs the frame a tick or two later. Outside the game
//! (menus, a load) no tick runs and the driver is not called: the last state it was given stands.
//!
//! * Off by default: nothing is looked for, loaded or called until it is asked for. Turned off, the driver is told so at the next tick, once.
//! * AMD cards only: on another card (or a driver without the interface) it is a no-op, said once.
//! * It yields while frame generation runs (any generator: our pacer, AMD's or Intel's swap chain, the last paced with XeLL): the driver is told
//!   off once when generation begins and on again when it ends, so no two hold the same frames.
//! * Its `maxFPS` is the engine's frame-rate cap (0, none, turns the driver's limiter off); `LARP_ANTILAG2_MAX_FPS=0` gives 0 whatever the
//!   cap, as other builds do.
//!
//! Ported from larp (`crates/larp-gpu/src/antilag.rs`, GPL-3.0-or-later), which has it from MrEikka/jaxe (amd 09023980) via RedHex 9ef8e0d3.
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock, PoisonError};

use windows::core::{GUID, HRESULT, Interface};

/// `IAmdExtAntiLagApi`.
const IID_ANTI_LAG: GUID = GUID::from_u128(0x44085fbe_e839_40c5_bf38_0ebc5ab4d0a6);

/// The SDK's `APIData_v1`.
#[repr(C)]
struct ApiDataV1 {
    size: u32,
    version: u32,
    mode: u32,
    control: *const u8,
    control_len: u32,
    max_fps: u32,
}
const _: () = {
    assert!(size_of::<ApiDataV1>() == 32);
    assert!(std::mem::offset_of!(ApiDataV1, mode) == 8);
    assert!(std::mem::offset_of!(ApiDataV1, control) == 16);
    assert!(std::mem::offset_of!(ApiDataV1, max_fps) == 28);
};

/// The SDK's modes (`ffx_antilag2_dx12.h`).
const MODE_ON: u32 = 1;
const MODE_OFF: u32 = 2;
const NONE: u32 = u32::MAX;

/// `IUnknown` and `Update`.
#[repr(C)]
struct Vtbl {
    _query: usize,
    _add_ref: usize,
    release: unsafe extern "system" fn(this: *mut c_void) -> u32,
    update: unsafe extern "system" fn(this: *mut c_void, data: *mut c_void) -> HRESULT,
}

struct Api(*mut c_void);
// SAFETY: the driver's interface, called only with [`GIVING`] held.
unsafe impl Send for Api {}
// SAFETY: as above.
unsafe impl Sync for Api {}

impl Api {
    /// The state: on or off, and the most frames a second. Only when either changes, as the SDK asks.
    fn state(&self, mode: u32, max_fps: u32) -> HRESULT {
        let mut data = ApiDataV1 { size: 32, version: 1, mode, control: std::ptr::null(), control_len: 0, max_fps };
        // SAFETY: the live interface, whose first word is its table; `data` lives through the call.
        unsafe { ((**(self.0 as *const *const Vtbl)).update)(self.0, (&raw mut data).cast()) }
    }

    /// Each tick's mark: no state, and the driver holds the tick here.
    fn hold(&self) -> HRESULT {
        // SAFETY: as above.
        unsafe { ((**(self.0 as *const *const Vtbl)).update)(self.0, std::ptr::null_mut()) }
    }
}

impl Drop for Api {
    fn drop(&mut self) {
        // SAFETY: the one reference the driver handed out.
        unsafe { ((**(self.0 as *const *const Vtbl)).release)(self.0) };
    }
}

/// The row: 0 not said, 1 off, 2 on.
static ROW: AtomicU8 = AtomicU8::new(0);
static GIVEN: AtomicU32 = AtomicU32::new(NONE);
static GIVEN_FPS: AtomicU32 = AtomicU32::new(NONE);
/// The driver refused a state: nothing more is asked of it in this run.
static REFUSED: AtomicBool = AtomicBool::new(false);
/// Whether it was asked for at the last state given (a change of the row told apart from one of frame generation, in the log).
static ASKED: AtomicBool = AtomicBool::new(false);
/// The driver's calls do not overlap.
static GIVING: Mutex<()> = Mutex::new(());
static API: OnceLock<Result<Api, String>> = OnceLock::new();

/// The row `antilag2`, any time from any thread; the driver hears it at the next tick.
pub(crate) fn ask(on: Option<bool>) {
    ROW.store(on.map_or(0, |on| if on { 2 } else { 1 }), Relaxed);
}

fn yes(value: Option<&str>) -> Option<bool> {
    match value?.trim().to_ascii_lowercase().as_str() {
        "1" | "on" | "true" | "yes" => Some(true),
        "0" | "off" | "false" | "no" => Some(false),
        _ => None,
    }
}

/// Whether it is asked for: `LARP_ANTILAG2` wins over the row; neither, off.
fn asked_of(env: Option<bool>, row: u8) -> bool {
    env.unwrap_or(row == 2)
}

fn wanted() -> bool {
    static ENV: OnceLock<Option<bool>> = OnceLock::new();
    asked_of(*ENV.get_or_init(|| yes(std::env::var("LARP_ANTILAG2").ok().as_deref())), ROW.load(Relaxed))
}

fn should_run(wanted: bool, generating: bool) -> bool {
    wanted && !generating
}

/// Frame generation runs now, by whomever.
fn generating() -> bool {
    super::xefg::presents() || super::fsrfg::presents() || matches!(super::generate::wanted(), Ok(1..))
}

/// For the menu: how it stands; nothing while it runs or is not asked for.
pub(crate) fn status() -> Option<String> {
    if !wanted() {
        return None;
    }
    if let Some(Err(why)) = API.get() {
        return Some(format!("Anti-Lag 2 is not to be had: {why}"));
    }
    if generating() {
        return Some("Anti-Lag 2 rests while frame generation runs".into());
    }
    (GIVEN.load(Relaxed) != MODE_ON).then(|| "Anti-Lag 2: from the next game tick".into())
}

/// `LARP_ANTILAG2_MAX_FPS`: the cap unless `0`.
fn limiter_asked(value: Option<&str>) -> bool {
    value.map(str::trim) != Some("0")
}

fn limiter_fps() -> u32 {
    static ON: OnceLock<bool> = OnceLock::new();
    let on = *ON.get_or_init(|| limiter_asked(std::env::var("LARP_ANTILAG2_MAX_FPS").ok().as_deref()));
    if on { super::frames::most().unwrap_or(0) } else { 0 }
}

/// The driver's interface, looked for at the first tick that wants it (never while it is off): AMD's cards only.
fn api(make: bool) -> Option<&'static Api> {
    let got = if make {
        API.get_or_init(|| {
            let made = super::card::get().filter(|_| super::card::amd()).ok_or_else(|| "not an AMD card".to_owned()).and_then(|c| create(&c.device));
            match &made {
                Ok(_) => tracing::info!("Anti-Lag 2: on"),
                Err(why) => tracing::info!("Anti-Lag 2: asked for, and not to be had: {why}"),
            }
            made
        })
    } else {
        API.get()?
    };
    got.as_ref().ok()
}

fn create(device: &windows::Win32::Graphics::Direct3D12::ID3D12Device) -> Result<Api, String> {
    use windows::Win32::System::LibraryLoader::{GetModuleHandleA, GetProcAddress};
    use windows::core::s;
    type Create = unsafe extern "system" fn(outer: *mut c_void, riid: *const GUID, out: *mut *mut c_void) -> HRESULT;
    // SAFETY: a question about a library AMD's driver loaded.
    let module = unsafe { GetModuleHandleA(s!("amdxc64.dll")) }.map_err(|_| "amdxc64.dll is not loaded".to_owned())?;
    // SAFETY: as above.
    let proc = unsafe { GetProcAddress(module, s!("AmdExtD3DCreateInterface")) }.ok_or_else(|| "the driver has no AmdExtD3DCreateInterface".to_owned())?;
    // SAFETY: the SDK's signature of it.
    let create: Create = unsafe { std::mem::transmute(proc) };
    let mut out = std::ptr::null_mut();
    // SAFETY: the renderer's device as the outer object, and a place for the answer.
    let hr = unsafe { create(device.as_raw(), &IID_ANTI_LAG, &mut out) };
    if hr.is_err() || out.is_null() {
        return Err(format!("the driver gives no IAmdExtAntiLagApi ({hr:?})"));
    }
    let api = Api(out);
    let max_fps = limiter_fps();
    let hr = api.state(MODE_ON, max_fps);
    if hr.is_err() {
        return Err(format!("the driver refuses it ({hr:?})"));
    }
    GIVEN.store(MODE_ON, Relaxed);
    GIVEN_FPS.store(max_fps, Relaxed);
    Ok(api)
}

/// A game tick begins, before it reads the pads: the state if it changed, then the driver's hold.
pub(super) fn tick_start() {
    if REFUSED.load(Relaxed) {
        return;
    }
    let wanted = wanted();
    // (Off, and the driver not on: all a tick costs without it.)
    if !wanted && GIVEN.load(Relaxed) != MODE_ON {
        return;
    }
    let run = should_run(wanted, generating());
    let (mode, max_fps) = if run { (MODE_ON, limiter_fps()) } else { (MODE_OFF, 0) };
    let _one = GIVING.lock().unwrap_or_else(PoisonError::into_inner);
    if !run && GIVEN.load(Relaxed) != MODE_ON {
        return;
    }
    let Some(api) = api(run) else { return };
    let (given, given_fps) = (GIVEN.load(Relaxed), GIVEN_FPS.load(Relaxed));
    if given == NONE || given != mode || given_fps != max_fps {
        if api.state(mode, max_fps).is_err() {
            REFUSED.store(true, Relaxed);
            tracing::warn!("Anti-Lag 2: the driver refuses a state; off for this run");
            return;
        }
        GIVEN.store(mode, Relaxed);
        GIVEN_FPS.store(max_fps, Relaxed);
        if given != NONE && run != (given == MODE_ON) {
            match wanted != ASKED.load(Relaxed) {
                true => tracing::info!("Anti-Lag 2: {}", if run { "on" } else { "off" }),
                false => tracing::info!("Anti-Lag 2: {}", if run { "frame generation stopped: on again" } else { "frame generation began: off meanwhile" }),
            }
        }
        if run && (given == NONE || given_fps != max_fps) {
            tracing::info!("Anti-Lag 2: at most {max_fps} frames a second (0: no limit of the driver's)");
        }
    }
    if run && api.hold().is_err() {
        static SAID: std::sync::Once = std::sync::Once::new();
        SAID.call_once(|| tracing::warn!("Anti-Lag 2: the driver refuses a tick's hold (said once)"));
    }
    ASKED.store(wanted, Relaxed);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_is_off_unless_asked_for_and_rests_while_frames_are_generated() {
        assert!(!asked_of(None, 0));
        assert!(!asked_of(None, 1));
        assert!(asked_of(None, 2));
        assert!(!asked_of(Some(false), 2));
        assert!(asked_of(Some(true), 1));
        assert!(!should_run(false, false));
        assert!(!should_run(true, true));
        assert!(should_run(true, false));
        assert_eq!(yes(Some(" ON ")), Some(true));
        assert_eq!(yes(Some("x")), None);
    }

    #[test]
    fn the_driver_gets_the_cap_unless_max_fps_is_0() {
        assert!(limiter_asked(None));
        assert!(limiter_asked(Some("cap")));
        assert!(!limiter_asked(Some(" 0 ")));
    }
}
