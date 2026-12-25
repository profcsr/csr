//! The kind of card the pack is made for (`csr_refpack::Card`: `amd-64`, `nvidia-32`, ...), from DXGI's list of cards
//! alone: no Direct3D device is made here, so the starter cannot upset a driver. The card is the one the native program
//! takes: Windows' first for high performance, or `HUSTLER_ADAPTER=#n` (the player's choice, from 1), software ones left out.
//!
//! The lanes of a wave are not asked (that takes a device): AMD's RDNA cards run waves of 64 at the most, NVIDIA's 32,
//! as the native program's start finds them on a device. `HUSTLER_PACK_LANES=32` makes an AMD card's pack `amd-32`, as there.
//! Intel's cards are not supported by csr's native renderer (the csr rule: NVIDIA Turing+ and AMD RDNA only).
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory2, DXGI_ADAPTER_DESC1, DXGI_ADAPTER_FLAG_SOFTWARE, DXGI_CREATE_FACTORY_FLAGS,
    DXGI_GPU_PREFERENCE_HIGH_PERFORMANCE, IDXGIAdapter1, IDXGIFactory6,
};

pub const AMD: u32 = 0x1002;
pub const NVIDIA: u32 = 0x10de;
pub const INTEL: u32 = 0x8086;

pub struct Found {
    pub vendor: u32,
    pub device: u32,
    pub name: String,
    pub memory_mib: u64,
}

/// The cards a player can choose, as the native program lists them (an earlier fork's `listed`, GPL-3.0-or-later; see NOTICE.md): each name
/// once, and none with next to nothing of its own memory while another has 2 GiB or more. `HUSTLER_ADAPTER=#n` counts
/// in this list.
pub fn cards() -> Result<Vec<Found>, String> {
    const ENOUGH_MIB: u64 = 2 << 10;
    let all = all()?;
    let first = |i: usize| all[..i].iter().all(|c| c.name != all[i].name);
    let large: Vec<usize> = (0..all.len())
        .filter(|&i| all[i].memory_mib >= ENOUGH_MIB && first(i))
        .collect();
    let keep: Vec<usize> = if large.is_empty() {
        (0..all.len()).filter(|&i| first(i)).collect()
    } else {
        large
    };
    Ok(all
        .into_iter()
        .enumerate()
        .filter(|(i, _)| keep.contains(i))
        .map(|(_, c)| c)
        .collect())
}

/// Every card DXGI lists for high performance, software ones left out.
fn all() -> Result<Vec<Found>, String> {
    // SAFETY: plain creations and queries of DXGI.
    unsafe {
        let factory: IDXGIFactory6 = CreateDXGIFactory2(DXGI_CREATE_FACTORY_FLAGS(0))
            .map_err(|e| format!("the list of graphics cards: {e}"))?;
        let all = (0..).map_while(|i| {
            factory
                .EnumAdapterByGpuPreference::<IDXGIAdapter1>(
                    i,
                    DXGI_GPU_PREFERENCE_HIGH_PERFORMANCE,
                )
                .ok()
        });
        Ok(all
            .filter_map(|card| card.GetDesc1().ok())
            .filter(|d: &DXGI_ADAPTER_DESC1| d.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 == 0)
            .map(|d| {
                let len = d
                    .Description
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(d.Description.len());
                Found {
                    vendor: d.VendorId,
                    device: d.DeviceId,
                    name: String::from_utf16_lossy(&d.Description[..len]),
                    memory_mib: d.DedicatedVideoMemory as u64 >> 20,
                }
            })
            .collect())
    }
}

/// The card the native program will take: `asked` is `HUSTLER_ADAPTER` (`#n`, from 1).
pub fn chosen(all: Vec<Found>, asked: Option<&str>) -> Option<Found> {
    let n = asked
        .and_then(|a| a.trim().trim_start_matches('#').parse::<usize>().ok())
        .filter(|&n| n > 0)
        .unwrap_or(1);
    all.into_iter().nth(n - 1)
}

/// The pack kind for a card of this maker. `lanes`: `HUSTLER_PACK_LANES`. Intel: refused.
pub fn kind(vendor: u32, lanes: Option<&str>) -> Result<csr_refpack::Card, String> {
    match vendor {
        AMD => {
            let lanes = if lanes.is_some_and(|l| l.trim() == "32") { 32 } else { 64 };
            Ok(csr_refpack::Card { nvidia: false, amd: true, lanes })
        }
        NVIDIA => Ok(csr_refpack::Card { nvidia: true, amd: false, lanes: 32 }),
        INTEL => Err("Intel graphics cards are not supported by the native renderer (the classic renderer is the fallback)".into()),
        other => Err(format!("a graphics card of maker {other:04x} is not supported by the native renderer")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinds_by_maker() {
        assert_eq!(kind(AMD, None).unwrap().to_string(), "amd-64");
        assert_eq!(kind(AMD, Some("32")).unwrap().to_string(), "amd-32");
        assert_eq!(kind(AMD, Some("16")).unwrap().to_string(), "amd-64");
        assert_eq!(kind(NVIDIA, Some("64")).unwrap().to_string(), "nvidia-32");
        assert!(kind(INTEL, None).is_err());
        assert!(kind(0x1234, None).is_err());
    }

    #[test]
    fn the_chosen_card() {
        let f = |v| Found {
            vendor: v,
            device: 0,
            name: String::new(),
            memory_mib: 0,
        };
        assert_eq!(chosen(vec![f(AMD), f(NVIDIA)], None).unwrap().vendor, AMD);
        assert_eq!(
            chosen(vec![f(AMD), f(NVIDIA)], Some("#2")).unwrap().vendor,
            NVIDIA
        );
        assert_eq!(chosen(vec![f(AMD)], Some("0")).unwrap().vendor, AMD);
        assert!(chosen(vec![f(AMD)], Some("#3")).is_none());
    }
}
