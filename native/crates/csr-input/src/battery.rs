//! What pad is held and how full its battery is, for the PAD row of csr's F9 panel (csr; larp's `gameinput/padcfg.rs`
//! battery part, there from jaxe's fork, GPL-3.0-or-later).
//!
//! A PlayStation pad read directly ([`super::playstation`]) has its battery in every input report: the reader hands the
//! report to [`ps_report`] (a few loads and one relaxed store). Otherwise the first XInput pad's level (XInput only says
//! empty, low, medium or full: an approximate percent). [`now`] asks at most every five seconds and is called only from
//! the panels' thread while the F9 panel shows: nothing here runs on the poll path but [`ps_report`].
//!
//! Not here (larp had it through SDL 3.2's power calls): the battery of a pad only SDL reads (another maker's); its row
//! then says nothing, rather than guess.
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::time::{Duration, Instant};

/// The PlayStation pad's battery from its reports: percent, then the power ([`Power`]) above it; `MAX` for none.
static PS_BATTERY: AtomicU32 = AtomicU32::new(u32::MAX);

/// How the pad is powered.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Power {
    #[default]
    Unknown = 0,
    Battery = 1,
    Charging = 2,
    Full = 3,
    Wired = 4,
}

/// The battery in a Sony HID input report, if the report has it.
pub(crate) fn ps_report(dualsense: bool, report: &[u8], bluetooth: bool) {
    if let Some((percent, power)) = ps_battery(dualsense, report, bluetooth) {
        PS_BATTERY.store(percent | (power as u32) << 8, Relaxed);
    }
}

fn ps_battery(dualsense: bool, report: &[u8], bluetooth: bool) -> Option<(u32, Power)> {
    let at = match (dualsense, report.first(), bluetooth) {
        (true, Some(0x01), false) => 53,
        (true, Some(0x31), true) => 54,
        (false, Some(0x01), false) => 30,
        (false, Some(0x11), _) => 32,
        _ => return None,
    };
    let status = *report.get(at)?;
    let level = u32::from(status & 0x0F);
    Some(if dualsense {
        match status >> 4 {
            0 => ((level * 10 + 5).min(100), Power::Battery),
            1 => ((level * 10 + 5).min(100), Power::Charging),
            2 => (100, Power::Full),
            _ => return None,
        }
    } else if status & 0x10 != 0 {
        if level >= 10 { (100, Power::Full) } else { (level * 10 + 5, Power::Charging) }
    } else {
        ((level * 10 + 5).min(100), Power::Battery)
    })
}

/// The PAD row's value as csr's panel takes it: `MAX` for no pad; else the percent in the low byte (255: the pad does not
/// say), the power above it, the kind above that (1 Xbox, 2 PlayStation) and 1 << 16 for a level XInput only guesses.
fn value(kind: u32, percent: Option<u32>, power: Power, approx: bool) -> u32 {
    percent.unwrap_or(255).min(255) | (power as u32) << 8 | kind << 12 | u32::from(approx) << 16
}

fn look() -> u32 {
    if super::playstation::present() {
        let raw = PS_BATTERY.load(Relaxed);
        return if raw == u32::MAX {
            value(2, None, Power::Unknown, false)
        } else {
            let power = match raw >> 8 {
                1 => Power::Battery,
                2 => Power::Charging,
                3 => Power::Full,
                4 => Power::Wired,
                _ => Power::Unknown,
            };
            value(2, Some(raw & 0xFF), power, false)
        };
    }
    PS_BATTERY.store(u32::MAX, Relaxed);
    xinput().unwrap_or(u32::MAX)
}

/// The first XInput pad's battery level.
fn xinput() -> Option<u32> {
    use windows_sys::Win32::UI::Input::XboxController::{
        BATTERY_DEVTYPE_GAMEPAD, BATTERY_TYPE_DISCONNECTED, BATTERY_TYPE_WIRED, XINPUT_BATTERY_INFORMATION, XINPUT_STATE, XInputGetBatteryInformation,
        XInputGetState,
    };
    for slot in 0..4u32 {
        let mut state = XINPUT_STATE::default();
        // SAFETY: room for the state.
        if unsafe { XInputGetState(slot, &mut state) } != 0 {
            continue;
        }
        let mut b = XINPUT_BATTERY_INFORMATION::default();
        // SAFETY: room for the answer.
        let asked = unsafe { XInputGetBatteryInformation(slot, BATTERY_DEVTYPE_GAMEPAD, &mut b) } == 0;
        return Some(match (asked, b.BatteryType) {
            (false, _) | (_, BATTERY_TYPE_DISCONNECTED) | (_, 0xFF) => value(1, None, Power::Unknown, true),
            (_, BATTERY_TYPE_WIRED) => value(1, None, Power::Wired, false),
            _ => value(1, Some(u32::from([5u8, 30, 65, 100][usize::from(b.BatteryLevel.min(3))])), Power::Battery, true),
        });
    }
    None
}

/// The pad and its battery as the PAD row takes it, looked at anew at most every five seconds.
pub fn now() -> u32 {
    static LAST: Mutex<Option<(Instant, u32)>> = Mutex::new(None);
    let mut last = LAST.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    match *last {
        Some((at, v)) if at.elapsed() < Duration::from_secs(5) => v,
        _ => {
            let v = look();
            *last = Some((Instant::now(), v));
            v
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sony_reports_say_the_battery_where_each_kind_has_it() {
        let mut usb = vec![0u8; 64];
        usb[0] = 0x01;
        usb[53] = 0x07;
        assert_eq!(ps_battery(true, &usb, false), Some((75, Power::Battery)));
        usb[53] = 0x14;
        assert_eq!(ps_battery(true, &usb, false), Some((45, Power::Charging)));
        usb[53] = 0x20;
        assert_eq!(ps_battery(true, &usb, false), Some((100, Power::Full)));
        let mut bt = vec![0u8; 78];
        bt[0] = 0x31;
        bt[54] = 0x0A;
        assert_eq!(ps_battery(true, &bt, true), Some((100, Power::Battery)));
        // DualShock 4: plugged in and full at level 10 or more.
        let mut ds4 = vec![0u8; 64];
        ds4[0] = 0x01;
        ds4[30] = 0x1B;
        assert_eq!(ps_battery(false, &ds4, false), Some((100, Power::Full)));
        assert_eq!(ps_battery(true, &[0x02; 64], false), None);
        assert_eq!(ps_battery(true, &[0x01; 10], false), None);
    }

    #[test]
    fn the_value_packs_as_the_panel_reads_it() {
        assert_eq!(value(1, Some(65), Power::Battery, true), 65 | 1 << 8 | 1 << 12 | 1 << 16);
        assert_eq!(value(2, Some(55), Power::Charging, false), 55 | 2 << 8 | 2 << 12);
        assert_eq!(value(2, None, Power::Unknown, false) & 0xFF, 255);
    }
}
