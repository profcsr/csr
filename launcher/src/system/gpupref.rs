//! Windows' per-program graphics preference (Settings > Display >
//! Graphics): on a PC with two cards, such as a laptop's built-in one and
//! its own, Windows can run a program on the power-saving card. The
//! program's choice is a value under the user's own key, named by the
//! program's path: `GpuPreference=2;` is "High performance". Other
//! settings in the same text (windowed-game optimisations, Auto HDR) are
//! kept as they are.

/// The user's key.
pub const KEY: &str = "Software\\Microsoft\\DirectX\\UserGpuPreferences";

/// "High performance".
pub const HIGH: u32 = 2;
/// "Power saving".
pub const LOW: u32 = 1;

/// The preference the text holds (`None`: none, Windows decides).
pub fn preference(text: &str) -> Option<u32> {
    text.split(';')
        .filter_map(|p| p.split_once('='))
        .find(|(k, _)| k.trim().eq_ignore_ascii_case("GpuPreference"))
        .and_then(|(_, v)| v.trim().parse().ok())
}

/// The text with the preference set to "High performance", the rest kept.
pub fn with_high(text: &str) -> String {
    let mut parts: Vec<String> = text
        .split(';')
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .filter(|p| {
            !p.split_once('=')
                .is_some_and(|(k, _)| k.trim().eq_ignore_ascii_case("GpuPreference"))
        })
        .map(str::to_string)
        .collect();
    parts.push(format!("GpuPreference={HIGH}"));
    let mut out = parts.join(";");
    out.push(';');
    out
}

/// The cards Windows would pick, in its two orders.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Cards {
    /// Hardware cards (not Windows' software one).
    pub count: usize,
    /// The first for "High performance".
    pub high: Option<String>,
    /// The first for "Power saving".
    pub low: Option<String>,
}

/// The program's preference as kept now (`None`: none set).
pub fn read(program: &std::path::Path) -> Option<u32> {
    #[cfg(windows)]
    {
        let name = program.display().to_string();
        match super::registry::read(super::registry::HKEY_CURRENT_USER, KEY, &name) {
            Ok(Some(super::registry::Value::Text(t))) => preference(&t),
            _ => None,
        }
    }
    #[cfg(not(windows))]
    {
        let _ = program;
        None
    }
}

/// Sets "High performance" for the program (the user's own key: no
/// administrator needed). It holds from the program's next start.
pub fn set_high(program: &std::path::Path) -> std::io::Result<()> {
    #[cfg(windows)]
    {
        use super::registry::{HKEY_CURRENT_USER, Value, read, write};
        let name = program.display().to_string();
        let old = match read(HKEY_CURRENT_USER, KEY, &name) {
            Ok(Some(Value::Text(t))) => t,
            _ => String::new(),
        };
        write(HKEY_CURRENT_USER, KEY, &name, &Value::Text(with_high(&old)))
            .map_err(|e| std::io::Error::from_raw_os_error(e as i32))
    }
    #[cfg(not(windows))]
    {
        let _ = program;
        Err(std::io::Error::other("Windows only"))
    }
}

/// Which cards Windows lists first for each preference.
pub fn cards() -> Cards {
    #[cfg(windows)]
    {
        use windows::Win32::Graphics::Dxgi::{
            CreateDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE, DXGI_GPU_PREFERENCE,
            DXGI_GPU_PREFERENCE_HIGH_PERFORMANCE, DXGI_GPU_PREFERENCE_MINIMUM_POWER, IDXGIAdapter1,
            IDXGIFactory6,
        };
        // SAFETY: plain DXGI enumeration; every interface is owned.
        unsafe {
            let Ok(f) = CreateDXGIFactory1::<IDXGIFactory6>() else {
                return Cards::default();
            };
            let hardware = |pref: DXGI_GPU_PREFERENCE| -> Vec<String> {
                (0..)
                    .map_while(|i| f.EnumAdapterByGpuPreference::<IDXGIAdapter1>(i, pref).ok())
                    .filter_map(|a| a.GetDesc1().ok())
                    .filter(|d| d.Flags & (DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32) == 0)
                    .map(|d| {
                        let end = d.Description.iter().position(|&c| c == 0).unwrap_or(0);
                        String::from_utf16_lossy(&d.Description[..end])
                            .trim()
                            .to_string()
                    })
                    .collect()
            };
            let high = hardware(DXGI_GPU_PREFERENCE_HIGH_PERFORMANCE);
            let low = hardware(DXGI_GPU_PREFERENCE_MINIMUM_POWER);
            Cards {
                count: high.len(),
                high: high.into_iter().next(),
                low: low.into_iter().next(),
            }
        }
    }
    #[cfg(not(windows))]
    Cards::default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_preference_is_read_and_set_with_the_rest_kept() {
        assert_eq!(preference(""), None);
        assert_eq!(preference("GpuPreference=1;"), Some(LOW));
        assert_eq!(
            preference("SwapEffectUpgradeEnable=1;GpuPreference=2;"),
            Some(HIGH)
        );
        assert_eq!(with_high(""), "GpuPreference=2;");
        assert_eq!(
            with_high("SwapEffectUpgradeEnable=1;GpuPreference=1;AutoHDREnable=1;"),
            "SwapEffectUpgradeEnable=1;AutoHDREnable=1;GpuPreference=2;"
        );
        assert_eq!(preference(&with_high("gpupreference=0;")), Some(HIGH));
    }
}
