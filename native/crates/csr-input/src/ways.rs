//! What the classic layer's rows about the mouse and the keys say, as switches the other parts here ask. (Its `gameinput/mouse.rs` and `gameinput/mouse/`,
//! `mapmouse.rs` and `modules/ime.rs`, GPL-3.0-or-later.) Who changes one writes it down; every one counts at once.
use std::sync::atomic::{AtomicU8, AtomicU32, AtomicUsize, Ordering::Relaxed};

use windows_sys::Win32::UI::Input::KeyboardAndMouse as kb;
use windows_sys::Win32::UI::WindowsAndMessaging::{WM_ACTIVATE, WM_SETFOCUS};

/// The rows that are on or off, in the order of their bits, and whether each is on by itself.
const SWITCHES: [(&str, bool); 11] = [
    ("wheel_invert", false),
    ("mouse_linear_look", true),
    ("mouse_capture", true),
    ("game_keyboard", true),
    ("bindings_only", false),
    ("wheel_hold", false),
    ("map_drag_invert", false),
    ("english_keyboard", false),
    // csr: on the weapon wheel the mouse wheel steps its panels (LB / RB); larp's `wheel_radial_panels`, off.
    ("wheel_radial_panels", false),
    // csr: in the pilot's seat the mouse flies (larp's `flight_mouse`), off.
    ("flight_mouse", false),
    // csr: on the map a wheel notch zooms the other way (larp's `LARP_MAP_WHEEL_INVERT`), off.
    ("map_wheel_invert", false),
];
/// The rows that the controls file keeps (`controls.ini`).
const IN_CONTROLS: [&str; 3] = ["wheel_invert", "mouse_linear_look", "lmb_melee"];

static ON: AtomicU32 = AtomicU32::new(0b0000_1110);
/// Of a wheel's selection, for each count of the mouse; 0: as the right stick's own sensitivity has it.
static WHEEL: AtomicU32 = AtomicU32::new(0);
/// 2.5 is what is usual.
static MAP_DRAG: AtomicU32 = AtomicU32::new(0x4020_0000);
static MELEE: AtomicU8 = AtomicU8::new(Melee::Off as u8);
/// csr: the look's multiplier while aiming a weapon on foot (`ads_sensitivity`, `LARP_ADS_SENS`); 0: 1, as it comes.
static ADS: AtomicU32 = AtomicU32::new(0);
/// csr: mouse counts from the middle to a full stick in a puzzle drag (`stick_drag_range`, `LARP_STICK_DRAG_RANGE`); 0: as the mouse's
/// positional stick has it.
static DRAG_RANGE: AtomicU32 = AtomicU32::new(0);
/// csr: the keyboard steering's ramp in ms (`smooth_steering`, `LARP_SMOOTH_STEERING`); 0: off, the keys steer at once.
static STEER_RAMP: AtomicU32 = AtomicU32::new(0);
/// csr: the keyboard gas's rise to full in ms (`gas_ramp`, `LARP_GAS_RAMP`); 0: off, the key gives full gas at once.
static GAS_RISE: AtomicU32 = AtomicU32::new(0);

/// What a left click presses on foot with nothing in the hands.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum Melee {
    #[default]
    Off,
    B,
    X,
    XAndTrigger,
}

impl Melee {
    pub fn parse(text: &str) -> Option<Melee> {
        match text.trim().to_ascii_lowercase().as_str() {
            "0" | "false" | "off" => Some(Melee::Off),
            "b" => Some(Melee::B),
            "x" => Some(Melee::X),
            "1" | "true" | "on" => Some(Melee::XAndTrigger),
            _ => None,
        }
    }
}

pub fn melee() -> Melee {
    [Melee::Off, Melee::B, Melee::X, Melee::XAndTrigger][usize::from(MELEE.load(Relaxed)) % 4]
}

/// Whether the row of that name is on.
pub fn on(row: &str) -> bool {
    SWITCHES.iter().position(|(of, _)| *of == row).is_some_and(|i| ON.load(Relaxed) >> i & 1 != 0)
}

/// Whether there is a row of that name here.
pub fn is(row: &str) -> bool {
    matches!(row, "lmb_melee" | "wheel_sensitivity" | "map_drag_sensitivity" | "ads_sensitivity" | "stick_drag_range" | "smooth_steering" | "gas_ramp") || SWITCHES.iter().any(|(of, _)| *of == row)
}

/// The row has this value from now on. `false`: there is no such row, or no such value.
pub fn say(row: &str, value: &str) -> bool {
    let number = |least: f32, most: f32| value.trim().parse::<f32>().ok().filter(|n| n.is_finite()).map(|n| n.clamp(least, most).to_bits());
    match row {
        "lmb_melee" => Melee::parse(value).map(|melee| MELEE.store(melee as u8, Relaxed)).is_some(),
        "wheel_sensitivity" => number(0.0005, 0.1).map(|n| WHEEL.store(n, Relaxed)).is_some(),
        "map_drag_sensitivity" => number(0.05, 50.0).map(|n| MAP_DRAG.store(n, Relaxed)).is_some(),
        "ads_sensitivity" => number(0.1, 2.0).map(|n| ADS.store(n, Relaxed)).is_some(),
        "stick_drag_range" if value.trim() == "0" => {
            DRAG_RANGE.store(0, Relaxed);
            true
        }
        "stick_drag_range" => number(50.0, 5000.0).map(|n| DRAG_RANGE.store(n, Relaxed)).is_some(),
        "gas_ramp" => {
            let ms = value.trim().parse::<u32>().ok().filter(|ms| *ms <= 5000);
            GAS_RISE.store(ms.unwrap_or(0), Relaxed);
            ms.is_some()
        }
        "smooth_steering" => {
            STEER_RAMP.store(crate::vehicle::steering_ramp_ms(value).map_or(0, f32::to_bits), Relaxed);
            true
        }
        _ => {
            let Some(i) = SWITCHES.iter().position(|(of, _)| *of == row) else { return false };
            let on = match value.trim().to_ascii_lowercase().as_str() {
                "1" | "on" | "true" | "yes" => true,
                "0" | "off" | "false" | "no" => false,
                _ => SWITCHES[i].1,
            };
            if on { ON.fetch_or(1 << i, Relaxed) } else { ON.fetch_and(!(1 << i), Relaxed) };
            if row == "english_keyboard" {
                english_changed(on);
            }
            true
        }
    }
}

/// Those of the controls file (`controls.ini`), `get` reading a line of it.
pub(crate) fn sync(get: impl Fn(&str) -> Option<String>) {
    for row in IN_CONTROLS {
        if let Some(value) = get(row) {
            say(row, &value);
        }
    }
}

/// A wheel's sensitivity, where the player chose one.
pub(crate) fn wheel_sensitivity() -> Option<f32> {
    Some(f32::from_bits(WHEEL.load(Relaxed))).filter(|n| *n > 0.0)
}

/// csr: the mouse look's multiplier while aiming a weapon on foot (1: as the look's own sensitivity has it). From larp
/// (`gameinput/mouse.rs` `ads_sensitivity`, larp-amd picks155x, GPL-3.0-or-later).
pub(crate) fn ads_sensitivity() -> f32 {
    match ADS.load(Relaxed) {
        0 => 1.0,
        bits => f32::from_bits(bits).clamp(0.1, 2.0),
    }
}

/// csr: mouse counts from the middle to a full stick in a puzzle drag, where the player chose them (50 to 5000). From larp
/// (`gameinput/mouse.rs` `stick_drag_range`, larp-amd picks155x, GPL-3.0-or-later).
pub(crate) fn stick_drag_range() -> Option<f32> {
    Some(f32::from_bits(DRAG_RANGE.load(Relaxed))).filter(|n| *n > 0.0)
}

/// csr: the keyboard gas's rise time, where the player turned it on.
pub(crate) fn gas_rise_ms() -> Option<u32> {
    Some(GAS_RISE.load(Relaxed)).filter(|ms| *ms > 0)
}

/// csr: the keyboard steering's ramp, where the player turned it on.
pub(crate) fn smooth_steering() -> Option<f32> {
    Some(f32::from_bits(STEER_RAMP.load(Relaxed))).filter(|n| *n > 0.0)
}

/// How far the map goes with the mouse: below nought the other way.
pub(crate) fn map_drag() -> f32 {
    f32::from_bits(MAP_DRAG.load(Relaxed)) * if on("map_drag_invert") { -1.0 } else { 1.0 }
}

/// English (US), language and layout.
const ENGLISH: usize = 0x0409_0409;
/// The layout there was before it.
static BEFORE: AtomicUsize = AtomicUsize::new(0);

/// The layout of an English (US) keyboard, if this PC has one.
fn english() -> Option<usize> {
    static FOUND: std::sync::OnceLock<Option<usize>> = std::sync::OnceLock::new();
    *FOUND.get_or_init(|| {
        // SAFETY: how many there are, and then the list into room for as many.
        let all = unsafe {
            let mut all = vec![std::ptr::null_mut(); kb::GetKeyboardLayoutList(0, std::ptr::null_mut()).max(0) as usize];
            let n = kb::GetKeyboardLayoutList(all.len() as i32, all.as_mut_ptr()).max(0) as usize;
            all.truncate(n);
            all
        };
        let found = all.into_iter().map(|layout| layout as usize).find(|layout| layout & 0xFFFF_FFFF == ENGLISH);
        if found.is_none() {
            tracing::warn!("input: no English (US) keyboard is installed, so the layout stays as it is");
        }
        found
    })
}

fn english_changed(on: bool) {
    let to = if on { english().unwrap_or(0) } else { BEFORE.swap(0, Relaxed) };
    if to != 0 {
        // SAFETY: a layout that is installed; for all threads, since the window's may be another.
        unsafe { kb::ActivateKeyboardLayout(to as kb::HKL, kb::KLF_SETFORPROCESS) };
    }
}

/// On the window's thread: it got the focus, so the English layout is its again.
pub(crate) fn window_message(message: u32, wparam: usize) {
    if !(message == WM_SETFOCUS || message == WM_ACTIVATE && wparam & 0xFFFF != 0) || !on("english_keyboard") {
        return;
    }
    let Some(layout) = english() else { return };
    // SAFETY: this thread's own layout, and one that is installed.
    unsafe {
        let before = kb::GetKeyboardLayout(0) as usize;
        if before != layout {
            BEFORE.store(before, Relaxed);
            kb::ActivateKeyboardLayout(layout as kb::HKL, 0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_is_by_itself_what_the_table_says() {
        for (row, usual) in SWITCHES {
            assert_eq!(on(row), usual, "{row}");
        }
        assert!(is("lmb_melee") && !is("sensitivity") && !say("sensitivity", "1") && !say("lmb_melee", "y"));
    }
}
