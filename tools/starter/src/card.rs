//! The kind of card the pack is made for (`csr_pack::Card`: `nvidia-32`, `amd-64-rdna2`, ...), from DXGI's list of cards
//! alone: no Direct3D device is made here, so the starter cannot upset a driver. The card is the one the native program
//! takes: Windows' first for high performance, or `HUSTLER_ADAPTER=#n` (the player's choice, from 1), software ones left out.
//!
//! The lanes of a wave are not asked (that takes a device): AMD's RDNA cards run waves of 64 at the most, NVIDIA's 32,
//! as the native program's start finds them on a device. `HUSTLER_PACK_LANES=32` makes an AMD card's pack `amd-32-<arch>`, as there.
//! An AMD card's architecture, which our translator's fixes go by, is its device id's, else its name's (as the launcher finds it).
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

/// The pack kind for a card of this maker, device and name. `lanes`: `HUSTLER_PACK_LANES`. Intel: refused.
pub fn kind(vendor: u32, device: u32, name: &str, lanes: Option<&str>) -> Result<csr_pack::Card, String> {
    let word = match vendor {
        AMD => {
            let lanes = if lanes.is_some_and(|l| l.trim() == "32") { 32 } else { 64 };
            format!("amd-{lanes}-{}", arch(device, name))
        }
        NVIDIA => "nvidia-32".to_owned(),
        INTEL => return Err("Intel graphics cards are not supported by the native renderer (the classic renderer is the fallback)".into()),
        other => return Err(format!("a graphics card of maker {other:04x} is not supported by the native renderer")),
    };
    word.parse()
}

/// An AMD card's architecture by its device id (Navi 21-24 RX 6000, Navi 31-33 RX 7000, Navi 44/48 RX 9000), else by its name
/// (`RX 6...`, `RX 7...`, `RX 9...`); `other` when neither says.
pub fn arch(device: u32, name: &str) -> &'static str {
    match device {
        0x73A0..=0x73FF | 0x7420..=0x743F => return "rdna2",
        0x7440..=0x749F => return "rdna3",
        0x7550..=0x75FF => return "rdna4",
        _ => {}
    }
    let upper = name.to_ascii_uppercase();
    let series = upper.split("RX ").skip(1).find_map(|rest| {
        let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
        (digits.len() == 4).then(|| digits.as_bytes()[0])
    });
    match series {
        Some(b'6') => "rdna2",
        Some(b'7') => "rdna3",
        Some(b'9') => "rdna4",
        _ => "other",
    }
}

/// The kind as the pack's note and the launcher name it: maker and lanes (`amd-64`, `amd-32`, `nvidia-32`).
pub fn short(card: csr_pack::Card) -> String {
    match card.maker {
        csr_pack::Maker::Nvidia => format!("nvidia-{}", card.lanes),
        csr_pack::Maker::Amd => format!("amd-{}", card.lanes),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinds_by_maker() {
        let rx6700 = "AMD Radeon RX 6700 XT";
        assert_eq!(kind(AMD, 0x73df, rx6700, None).unwrap().to_string(), "amd-64-rdna2");
        assert_eq!(kind(AMD, 0x73df, rx6700, Some("32")).unwrap().to_string(), "amd-32-rdna2");
        assert_eq!(kind(AMD, 0x73df, rx6700, Some("16")).unwrap().to_string(), "amd-64-rdna2");
        assert_eq!(kind(AMD, 0x744c, "AMD Radeon RX 7900 XTX", None).unwrap().to_string(), "amd-64-rdna3");
        assert_eq!(kind(AMD, 0x7550, "AMD Radeon RX 9070 XT", None).unwrap().to_string(), "amd-64-rdna4");
        assert_eq!(kind(AMD, 0xffff, "AMD Radeon RX 7600", None).unwrap().to_string(), "amd-64-rdna3");
        assert_eq!(kind(AMD, 0xffff, "AMD Radeon Graphics", None).unwrap().to_string(), "amd-64-other");
        assert_eq!(kind(NVIDIA, 0x2484, "NVIDIA GeForce RTX 3070", Some("64")).unwrap().to_string(), "nvidia-32");
        assert_eq!(short(kind(AMD, 0x73df, rx6700, None).unwrap()), "amd-64");
        assert_eq!(short(kind(AMD, 0x73df, rx6700, Some("32")).unwrap()), "amd-32");
        assert_eq!(short(kind(NVIDIA, 0x2484, "", None).unwrap()), "nvidia-32");
        assert!(kind(INTEL, 0x56a0, "Intel Arc", None).is_err());
        assert!(kind(0x1234, 0, "", None).is_err());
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
