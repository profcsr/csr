//! NVIDIA's low latency mode, "Reflex" (`docs/PC_RENDER.md`, "Reflex").
//!
//! The driver holds the engine's thread at the start of a tick of the game until the card can take the frame that tick makes, so what the player
//! does is read as late as it can be. For that it is called there, and it is told where a frame's simulation, its lists and its present begin and end,
//! each time with the frame's number. The number is given at the tick and goes along with the frame:
//!
//! * the tick's thread turns the frame heaps once the frame is built ([`frame_built`]);
//! * the engine's thread that draws takes it from there as it begins ([`posting`]), and puts it into a queue;
//! * the thread that feeds the card takes the oldest as its frame begins ([`submit_begin`]), and the present after that carries it.
//!
//! A frame no tick built (the loading screen) gets a number of its own. The driver is not loaded before the mode is on, and on a card that is not
//! NVIDIA's nothing happens but one line in the log. From an earlier fork's `reflex.rs` (GPL-3.0-or-later; see NOTICE.md).
//!
//! While Intel's XeSS frame generation presents with XeLL at the game tick ([`super::xefg::carries`], larp's `LARP_XELL_TICK`, on unless asked
//! otherwise), XeLL takes the wait and the markers by the same numbers in Reflex's place, on any card (from larp's `reflex.rs`, which has it from
//! Clancy 950e4c15). A present's start is marked right before the present, after XeSS was given the frame (mothercore 2ed3694's order), and a
//! frame that never comes to a present has its start and end marked all the same.
use std::collections::VecDeque;
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, AtomicUsize, Ordering::*};
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::Instant;

use csr_game::hooks::Hooks;
use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory2, DXGI_CREATE_FACTORY_FLAGS, IDXGIAdapter1, IDXGIFactory4};
use windows::core::Interface;

use super::driver_profile::{Driver, NVIDIA};

const SET_SLEEP_MODE: u32 = 0xac1c_a9e0;
const SLEEP: u32 = 0x852c_d1d2;
const SET_LATENCY_MARKER: u32 = 0xd998_4c05;

/// `NV_SET_SLEEP_MODE_PARAMS_V1`.
#[repr(C)]
struct SleepMode {
    version: u32,
    low_latency: u8,
    boost: u8,
    /// The shortest frame it allows; 0: no limit.
    least_us: u32,
    markers: u8,
    least_queue_time: u8,
    rest: [u8; 30],
}

/// `NV_LATENCY_MARKER_PARAMS_V1`.
#[repr(C)]
struct Marker {
    version: u32,
    frame: u64,
    kind: u32,
    rest: [u64; 8],
}

const _: () = assert!(size_of::<SleepMode>() == 44 && size_of::<Marker>() == 88);

const fn version<T>() -> u32 {
    size_of::<T>() as u32 | 1 << 16
}

/// `NV_LATENCY_MARKER_TYPE`.
#[derive(Clone, Copy)]
#[repr(u32)]
enum Kind {
    SimulationStart = 0,
    SimulationEnd = 1,
    SubmitStart = 2,
    SubmitEnd = 3,
    PresentStart = 4,
    PresentEnd = 5,
    /// NVIDIA's overlay asked for the latency of the frame in flight ([`window_message`]).
    PcLatencyPing = 8,
}

struct Api {
    /// (It lives as long as the process.)
    device: usize,
    set_sleep_mode: unsafe extern "C" fn(*mut c_void, *mut SleepMode) -> i32,
    sleep: unsafe extern "C" fn(*mut c_void) -> i32,
    marker: unsafe extern "C" fn(*mut c_void, *mut Marker) -> i32,
}

const OFF: u8 = 0;
const ON: u8 = 1;
const BOOST: u8 = 2;
/// The driver has not been told anything yet.
const NOTHING: u8 = u8::MAX;

/// Looked for when the mode is first to be on.
static API: OnceLock<Result<Api, String>> = OnceLock::new();
static WANTED: AtomicU8 = AtomicU8::new(ON);
static GIVEN: AtomicU8 = AtomicU8::new(NOTHING);
static ACTIVE: AtomicBool = AtomicBool::new(false);

/// What the setting says: 0 off, 1 on, 2 on with the card at its highest clock; none: on. Any thread, any time: the engine's next thread that comes by
/// tells the driver.
pub(crate) fn set(value: Option<f64>) {
    WANTED.store(mode(value), Relaxed);
}

/// The mode the driver is in, by the same numbers.
pub(super) fn now() -> u8 {
    if ACTIVE.load(Relaxed) { GIVEN.load(Relaxed) } else { OFF }
}

fn mode(value: Option<f64>) -> u8 {
    match value {
        None => ON,
        Some(v) if v >= 1.5 => BOOST,
        Some(v) if v >= 0.5 => ON,
        Some(_) => OFF,
    }
}

/// The mode the driver is to be in: the setting's, and at least on while DLSS frame generation is to make pictures, which NVIDIA requires of
/// it (vodka v0.9.2: "DLSS Frame Generation turns Reflex on when it is set to off", GPL-3.0-or-later). Only DLSS's, which only NVIDIA's cards have.
fn wanted(setting: u8, dlss_generates: bool) -> u8 {
    if dlss_generates { setting.max(ON) } else { setting }
}

/// DLSS frame generation is to make pictures, as the last tick found ([`ticking`], away from the renderer's locks).
static DLSS_GENERATES: AtomicBool = AtomicBool::new(false);

fn api() -> Option<&'static Api> {
    static RAISED: AtomicBool = AtomicBool::new(false);
    let setting = WANTED.load(Relaxed);
    let wanted = wanted(setting, DLSS_GENERATES.load(Relaxed));
    if RAISED.swap(wanted != setting, Relaxed) != (wanted != setting) {
        tracing::info!("Reflex: {}", if wanted != setting { "on while DLSS frame generation makes pictures (it needs it)" } else { "as the setting says again" });
    }
    if GIVEN.load(Acquire) != wanted {
        give(wanted);
    }
    if ACTIVE.load(Relaxed) { API.get()?.as_ref().ok() } else { None }
}

#[cold]
fn give(wanted: u8) {
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(PoisonError::into_inner);
    if GIVEN.load(Relaxed) == wanted {
        return;
    }
    let on = wanted != OFF;
    let api = if on { Some(API.get_or_init(load)) } else { API.get() };
    let active = match api {
        None => false,
        Some(Err(why)) => {
            if on {
                tracing::info!("Reflex: not there: {why}");
            }
            false
        }
        Some(Ok(api)) => {
            let boost = wanted == BOOST;
            let mut mode = SleepMode {
                version: version::<SleepMode>(),
                low_latency: on.into(),
                boost: boost.into(),
                least_us: 0,
                markers: 1,
                least_queue_time: 0,
                rest: [0; 30],
            };
            // SAFETY: the renderer's device, and a structure of the version it names.
            let answer = unsafe { (api.set_sleep_mode)(api.device as *mut c_void, &mut mode) };
            if answer != 0 {
                tracing::warn!("Reflex: the driver refuses the low latency mode: {answer}");
            } else {
                tracing::info!("Reflex: low latency mode {}", if boost { "on, with boost" } else if on { "on" } else { "off" });
            }
            if on && answer == 0 {
                super::pclstats::init();
            }
            on && answer == 0
        }
    };
    if !active {
        // (Numbers of before are not to come up when it is on again.)
        BUILT.store(0, Relaxed);
        FRAME.store(0, Relaxed);
        *submitting() = Submitting::new();
    }
    ACTIVE.store(active, Relaxed);
    GIVEN.store(wanted, Release);
}

fn load() -> Result<Api, String> {
    let device = &super::card::get().ok_or("there is no device")?.device;
    // SAFETY: plain queries about the card the device is of.
    let vendor = unsafe {
        let factory: IDXGIFactory4 = CreateDXGIFactory2(DXGI_CREATE_FACTORY_FLAGS(0)).map_err(|e| format!("which card it is: {e}"))?;
        let card: IDXGIAdapter1 = factory.EnumAdapterByLuid(device.GetAdapterLuid()).map_err(|e| format!("which card it is: {e}"))?;
        card.GetDesc1().map_err(|e| format!("which card it is: {e}"))?.VendorId
    };
    if vendor != NVIDIA {
        return Err("the card is not NVIDIA's".into());
    }
    let driver = Driver::load().map_err(|why| why.0)?;
    // SAFETY: the driver's functions of these numbers, with their signatures from `nvapi.h`.
    unsafe {
        Ok(Api {
            device: device.as_raw() as usize,
            set_sleep_mode: driver.get(SET_SLEEP_MODE).map_err(|why| why.0)?,
            sleep: driver.get(SLEEP).map_err(|why| why.0)?,
            marker: driver.get(SET_LATENCY_MARKER).map_err(|why| why.0)?,
        })
    }
}

// ---- The frames' numbers ------------------------------------------------------------------------------------------------------------------

/// The last number given; the first is 1.
static LAST: AtomicU64 = AtomicU64::new(0);

fn number() -> u64 {
    LAST.fetch_add(1, Relaxed) + 1
}

/// The tick that runs, the last one that turned the heaps, and the frame that is built and that nobody draws yet (0: none).
static TICK: AtomicU64 = AtomicU64::new(0);
static TURNED: AtomicU64 = AtomicU64::new(0);
static BUILT: AtomicU64 = AtomicU64::new(0);
/// See [`frame`].
static FRAME: AtomicU64 = AtomicU64::new(0);

/// The number of the frame the card is being fed with now, which is the one in the markers of its present; it stays until the next frame begins.
/// 0: the mode is off, or not there.
#[allow(dead_code)]
pub(crate) fn frame() -> u64 {
    if numbered() { FRAME.load(Relaxed) } else { 0 }
}

/// The number of the frame the next present shows, which XeSS is told (0: nobody numbers frames now).
pub(super) fn presenting() -> u64 {
    if numbered() { PRESENTING.load(Relaxed) } else { 0 }
}

/// Frames are numbered: Reflex is on, or XeLL takes its place.
fn numbered() -> bool {
    ACTIVE.load(Relaxed) || super::xefg::carries()
}

/// Who is given the wait and the markers.
#[derive(Clone, Copy)]
enum To {
    Driver(&'static Api),
    /// Intel's XeLL ([`super::xefg`]).
    Xell,
}

fn to() -> Option<To> {
    if super::xefg::carries() {
        // (On from before XeLL took the markers: off now. Only one of the two may hold the engine.)
        if ACTIVE.load(Relaxed) {
            give(OFF);
        }
        return Some(To::Xell);
    }
    api().map(To::Driver)
}

/// So many frames wait at the most; more are of items that never came.
const POSTED: usize = 4;

/// Numbers, and whether a tick gave them.
struct Submitting {
    posted: VecDeque<(u64, bool)>,
    current: Option<(u64, bool)>,
}

impl Submitting {
    const fn new() -> Submitting {
        Submitting { posted: VecDeque::new(), current: None }
    }

    /// The frame with number `built` is drawn from here on (0: nobody built it).
    fn post(&mut self, built: u64) {
        self.posted.push_back(if built != 0 { (built, true) } else { (number(), false) });
        while self.posted.len() > POSTED {
            self.posted.pop_front();
        }
    }

    fn begin(&mut self) -> u64 {
        let next = self.posted.pop_front().unwrap_or_else(|| (number(), false));
        self.current = Some(next);
        next.0
    }

    fn present(&mut self) -> (u64, bool) {
        self.current.take().unwrap_or_else(|| (number(), false))
    }
}

static SUBMITTING: Mutex<Submitting> = Mutex::new(Submitting::new());

fn submitting() -> MutexGuard<'static, Submitting> {
    SUBMITTING.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Since the last line: sleeps, their microseconds, the longest; presents with a tick's number, and with one of their own; calls refused.
static COUNTS: [AtomicU64; 6] = [const { AtomicU64::new(0) }; 6];

fn mark(to: To, frame: u64, kind: Kind) {
    let api = match to {
        To::Driver(api) => api,
        To::Xell => return super::xefg::marker(frame, kind as u32),
    };
    let mut marker = Marker { version: version::<Marker>(), frame, kind: kind as u32, rest: [0; 8] };
    // SAFETY: the renderer's device, and a structure of the version it names.
    let answer = unsafe { (api.marker)(api.device as *mut c_void, &mut marker) };
    COUNTS[5].fetch_add((answer != 0).into(), Relaxed);
    super::pclstats::marker(kind as u32, frame);
}

/// A message of the game's window: the ping of PC Latency Stats ([`super::pclstats`]) is answered with Reflex's ping marker of the frame in
/// flight, so NVIDIA's overlay reads the game's latency. Any other message, or Reflex not through the driver, returns at once.
pub(crate) fn window_message(message: u32) {
    let ping = super::pclstats::ping_message();
    if ping == 0 || message != ping || !ACTIVE.load(Relaxed) || super::xefg::carries() {
        return;
    }
    let frame = match TICK.load(Relaxed) {
        0 => LAST.load(Relaxed),
        tick => tick,
    };
    if let (Some(Ok(api)), true) = (API.get(), frame != 0) {
        mark(To::Driver(api), frame, Kind::PcLatencyPing);
    }
}

fn slept(us: u64) {
    COUNTS[0].fetch_add(1, Relaxed);
    COUNTS[1].fetch_add(us, Relaxed);
    COUNTS[2].fetch_max(us, Relaxed);
}

fn tick_begins() {
    let Some(to) = to() else { return };
    let frame = match to {
        To::Driver(api) => {
            let began = Instant::now();
            // SAFETY: the renderer's device.
            let answer = unsafe { (api.sleep)(api.device as *mut c_void) };
            slept(began.elapsed().as_micros() as u64);
            COUNTS[5].fetch_add((answer != 0).into(), Relaxed);
            number()
        }
        To::Xell => {
            // (XeLL's wait is for a frame of a number.)
            let frame = number();
            if let Some(us) = super::xefg::sleep_before(frame) {
                slept(us);
                // Far too long three times in a row (over 250 ms): XeLL gets everything at the present again.
                static LONG: AtomicU64 = AtomicU64::new(0);
                if us <= 250_000 {
                    LONG.store(0, Relaxed);
                } else if LONG.fetch_add(1, Relaxed) + 1 >= 3 {
                    LONG.store(0, Relaxed);
                    super::xefg::untick();
                    tracing::warn!("XeLL: its wait before the game tick was over 250 ms 3 times in a row ({} ms the last); it waits at the present until the row is set again", us / 1000);
                }
            }
            super::xefg::begins(frame, true);
            frame
        }
    };
    TICK.store(frame, Relaxed);
    mark(to, frame, Kind::SimulationStart);
}

fn tick_ends() {
    let frame = TICK.swap(0, Relaxed);
    if let Some(to) = to().filter(|_| frame != 0) {
        mark(to, frame, Kind::SimulationEnd);
    }
}

/// `frame` has no tick of its own here (or one from before XeLL was there): XeLL has its wait and an empty simulation all the same, or it would
/// not know the number.
fn begin_late(to: To, frame: u64) {
    if matches!(to, To::Xell) && !super::xefg::has_begun(frame) {
        super::xefg::sleep_before(frame);
        super::xefg::begins(frame, false);
        mark(to, frame, Kind::SimulationStart);
        mark(to, frame, Kind::SimulationEnd);
    }
}

/// The frame heaps turn: the tick has built its frame. (Outside of a tick, and at its second turn, nothing.)
pub(super) fn frame_built() {
    let frame = TICK.load(Relaxed);
    if frame != 0 && TURNED.swap(frame, Relaxed) != frame {
        BUILT.store(frame, Relaxed);
    }
}

/// The thread that feeds the card begins a frame.
pub(super) fn submit_begin() {
    let Some(to) = to() else { return };
    let frame = submitting().begin();
    FRAME.store(frame, Relaxed);
    PRESENTING.store(frame, Relaxed);
    begin_late(to, frame);
    mark(to, frame, Kind::SubmitStart);
}

/// The number of the frame being presented (it is the one being fed until its present), and whether its present's start is marked.
static PRESENTING: AtomicU64 = AtomicU64::new(0);
static STARTED: AtomicBool = AtomicBool::new(true);

/// Once the window's list is made, before XeSS is given the frame: the frame's number for [`present_start`] and [`present_end`] (0: nobody numbers
/// frames). Its present's start is marked later, by [`present_start`].
pub(super) fn present_begin() -> u64 {
    let Some(to) = to() else { return 0 };
    let (frame, ticked) = submitting().present();
    FRAME.store(frame, Relaxed);
    COUNTS[if ticked { 3 } else { 4 }].fetch_add(1, Relaxed);
    begin_late(to, frame);
    mark(to, frame, Kind::SubmitEnd);
    PRESENTING.store(frame, Relaxed);
    STARTED.store(false, Relaxed);
    frame
}

/// The window's present of the frame [`present_begin`] gave comes next: right before it, once XeSS has its number
/// ([`super::xefg::before_present`]): what XeSS is told of a frame after its present's start may miss that present.
pub(super) fn present_start(frame: u64) {
    if let Some(to) = to().filter(|_| frame != 0) {
        started(to, frame);
    }
}

pub(super) fn present_end(frame: u64) {
    if let Some(to) = to().filter(|_| frame != 0) {
        // (A frame that never came to the present has its start marked here: both ends of every frame's present are marked.)
        started(to, frame);
        mark(to, frame, Kind::PresentEnd);
    }
}

/// Marks the present's start, once a present.
fn started(to: To, frame: u64) {
    if !STARTED.swap(true, Relaxed) {
        mark(to, frame, Kind::PresentStart);
    }
}

/// What was counted since the last line; none while the mode is off.
pub(super) fn line() -> Option<String> {
    let [sleeps, slept, longest, ticked, own, refused] = COUNTS.each_ref().map(|c| c.swap(0, Relaxed));
    let who = if super::xefg::carries() { "XeLL" } else { "Reflex" };
    numbered().then(|| {
        let each = slept as f64 / 1000.0 / sleeps.max(1) as f64;
        format!(
            "{who}: {sleeps} sleeps before a tick, {each:.1} ms each, the longest {:.1} ms; {ticked} presents with a tick's number, {own} with one of their own; {refused} calls refused",
            longest as f64 / 1000.0
        )
    })
}

// ---- What the engine calls ----------------------------------------------------------------------------------------------------------------

static TICKING: AtomicUsize = AtomicUsize::new(0);
static POSTING: AtomicUsize = AtomicUsize::new(0);

/// In place of the engine's tick of the game in play, which reads the pads, moves the world and builds the frame.
extern "system" fn ticking(state: usize) -> usize {
    // SAFETY: what the detour left there: the engine's function, with this signature.
    let original: extern "system" fn(usize) -> usize = unsafe { std::mem::transmute(TICKING.load(Acquire)) };
    // (AMD's Anti-Lag 2, where it is asked for: its hold right before the pads are read, as Reflex's.)
    super::antilag::tick_start();
    DLSS_GENERATES.store(WANTED.load(Relaxed) == OFF && super::generate::dlss_wanted(), Relaxed);
    tick_begins();
    let done = original(state);
    tick_ends();
    done
}

/// In place of the engine's function by which the thread that draws begins a frame. `token`: 0 for a new one; one that is shown again has its own, and no
/// beginning on the thread that feeds the card. (The upscaler asks for its resets here: a function's place can be taken once.)
extern "system" fn posting(token: u64) -> u64 {
    // SAFETY: as above.
    let original: extern "system" fn(u64) -> u64 = unsafe { std::mem::transmute(POSTING.load(Acquire)) };
    super::upscaler::frame_begins();
    super::bgmode::frame_begins();
    crate::engine::rt_tune::frame();
    let built = BUILT.swap(0, Relaxed);
    if token == 0 && numbered() {
        submitting().post(built);
    }
    original(token)
}

/// Without the first there is no sleep, without the second frames have numbers of their own: the game runs either way.
///
/// # Safety
/// `base` is where the program of `hooks` is mapped; nothing of it runs yet.
pub unsafe fn install(base: usize, hooks: &'static Hooks) {
    for (f, ours, original, what) in [
        (&hooks.ingame_tick, ticking as *const () as usize, &TICKING, "the tick of the game"),
        (&hooks.post_frame_token, posting as *const () as usize, &POSTING, "the beginning of a frame that is drawn"),
    ] {
        let Some(f) = f else {
            tracing::warn!("Reflex: {what} is not in the table for this build");
            continue;
        };
        // SAFETY: by contract; the bytes are compared.
        if let Err(e) = unsafe { csr_loader::detour(base + f.rva, f.entry, f.rip_relative, ours, original) } {
            tracing::warn!("Reflex: {what} at +{:#x}: {e}", f.rva);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_setting_has_three_values_and_is_on_by_itself() {
        assert_eq!([None, Some(0.0), Some(1.0), Some(2.0)].map(mode), [ON, OFF, ON, BOOST]);
    }

    #[test]
    fn dlss_frame_generation_has_it_on() {
        assert_eq!([OFF, ON, BOOST].map(|s| wanted(s, true)), [ON, ON, BOOST]);
        assert_eq!([OFF, ON, BOOST].map(|s| wanted(s, false)), [OFF, ON, BOOST]);
    }

    #[test]
    fn structures_say_their_size_and_lie_as_the_driver_has_them() {
        assert_eq!((version::<SleepMode>(), version::<Marker>()), (0x1_002c, 0x1_0058));
        assert_eq!((std::mem::offset_of!(SleepMode, least_us), std::mem::offset_of!(SleepMode, markers)), (8, 12));
        assert_eq!((std::mem::offset_of!(Marker, frame), std::mem::offset_of!(Marker, kind)), (8, 16));
    }

    #[test]
    fn a_ticks_number_arrives_at_its_present() {
        let mut s = Submitting::new();
        // Two frames on their way: the older one is first.
        s.post(1001);
        s.post(1002);
        assert_eq!((s.begin(), s.present()), (1001, (1001, true)));
        assert_eq!((s.begin(), s.present()), (1002, (1002, true)));
        // Nobody built it, or it never began: a number of its own, each time another.
        s.post(0);
        let own = s.begin();
        assert_eq!(s.present(), (own, false));
        assert!(s.present().0 > own);
        // Items that never came are dropped, the oldest first.
        (1..=6).for_each(|n| s.post(2000 + n));
        assert_eq!((s.posted.len(), s.begin()), (POSTED, 2003));
    }

    #[test]
    fn heaps_that_turn_outside_of_a_tick_build_nothing() {
        frame_built();
        assert_eq!(BUILT.load(Relaxed), 0);
        TICK.store(7, Relaxed);
        frame_built();
        assert_eq!(BUILT.swap(0, Relaxed), 7);
        frame_built();
        assert_eq!(BUILT.load(Relaxed), 0, "its second turn");
        TICK.store(0, Relaxed);
        assert_eq!(frame(), 0, "the mode is off");
    }
}
