//! What the PC has: graphics card, processor, memory, display, Windows.
//! Used only to show the user, to pick the engine build and to suggest
//! settings; never stored or sent anywhere.

pub mod checks;
pub mod cpu;
pub mod fixes;
pub mod gpupref;
pub mod hooks;
pub mod memory;
pub mod nvprofile;
pub mod registry;

pub use cpu::{CpuFeatures, CpuTier};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GpuVendor {
    Amd,
    Nvidia,
    Intel,
    #[default]
    Other,
}

impl GpuVendor {
    /// From the PCI vendor id DXGI reports.
    pub fn from_pci(id: u32) -> Self {
        match id {
            0x1002 | 0x1022 => GpuVendor::Amd,
            0x10DE => GpuVendor::Nvidia,
            0x8086 => GpuVendor::Intel,
            _ => GpuVendor::Other,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            GpuVendor::Amd => "AMD",
            GpuVendor::Nvidia => "NVIDIA",
            GpuVendor::Intel => "Intel",
            GpuVendor::Other => "-",
        }
    }
}

/// The card's generation, read from its name as the engine's own
/// recommendations do.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GpuFamily {
    Rtx20,
    Rtx30,
    Rtx40,
    Rtx50,
    /// An NVIDIA card without ray tracing (GTX).
    NvidiaOld,
    /// Radeon RX 6000.
    Rdna2,
    /// Radeon RX 7000.
    Rdna3,
    /// Radeon RX 9000.
    Rdna4,
    /// An older Radeon, or graphics built into a processor.
    AmdOther,
    /// Arc B-series.
    ArcB,
    /// Arc A-series.
    ArcA,
    IntelOther,
    #[default]
    Unknown,
}

impl GpuFamily {
    /// The card's kind by its name: the same rules as the engine's F10
    /// recommender (`settings/recommend.rs` `family`), so both agree.
    pub fn from_name(vendor: GpuVendor, name: &str) -> Self {
        let n = name.to_ascii_uppercase();
        // The digits after `tag`, as a number ("RX 6700 XT" -> 6700).
        let after = |tag: &str| -> Option<u32> {
            let i = n.find(tag)? + tag.len();
            let digits: String = n[i..]
                .trim_start()
                .chars()
                .take_while(|c| c.is_ascii_digit())
                .collect();
            digits.parse().ok()
        };
        let words = |s: &str| -> Vec<String> {
            s.split(|c: char| !c.is_ascii_alphanumeric())
                .map(str::to_string)
                .collect()
        };
        match vendor {
            GpuVendor::Nvidia => {
                let ada = words(&n).iter().any(|w| w == "ADA");
                let quadro = n.contains("QUADRO");
                match after("RTX") {
                    _ if ada => GpuFamily::Rtx40,
                    Some(m) if (5000..6000).contains(&m) && !quadro => GpuFamily::Rtx50,
                    Some(m) if (4000..5000).contains(&m) && !quadro => GpuFamily::Rtx40,
                    Some(m) if (3000..4000).contains(&m) => GpuFamily::Rtx30,
                    Some(m) if (2000..3000).contains(&m) => GpuFamily::Rtx20,
                    // Workstation RTX cards (A-series, Quadro, Titan) have ray tracing too.
                    _ if n.contains("RTX") => GpuFamily::Rtx30,
                    _ => GpuFamily::NvidiaOld,
                }
            }
            GpuVendor::Amd => match after("RX") {
                Some(m) if m >= 9000 => GpuFamily::Rdna4,
                Some(m) if m >= 7000 => GpuFamily::Rdna3,
                Some(m) if m >= 6000 => GpuFamily::Rdna2,
                _ => GpuFamily::AmdOther,
            },
            GpuVendor::Intel => {
                let Some(arc) = n.find("ARC").map(|i| words(&n[i..])) else {
                    return GpuFamily::IntelOther;
                };
                let model = |c: char| {
                    arc.iter().any(|w| {
                        w.len() >= 4
                            && w.starts_with(c)
                            && w[1..4].chars().all(|d| d.is_ascii_digit())
                            && (c == 'A' || w[1..].chars().all(|d| d.is_ascii_digit()))
                    })
                };
                if model('B') {
                    GpuFamily::ArcB
                } else if model('A') {
                    GpuFamily::ArcA
                } else {
                    GpuFamily::IntelOther
                }
            }
            GpuVendor::Other => GpuFamily::Unknown,
        }
    }

    /// Cards the engine's release builds run on (ray tracing, the D3D12
    /// features it needs).
    pub fn supported(self) -> bool {
        matches!(
            self,
            GpuFamily::Rtx20
                | GpuFamily::Rtx30
                | GpuFamily::Rtx40
                | GpuFamily::Rtx50
                | GpuFamily::Rdna2
                | GpuFamily::Rdna3
                | GpuFamily::Rdna4
                | GpuFamily::ArcB
        )
    }

    pub fn label(self) -> &'static str {
        match self {
            GpuFamily::Rtx20 => "RTX 20",
            GpuFamily::Rtx30 => "RTX 30",
            GpuFamily::Rtx40 => "RTX 40",
            GpuFamily::Rtx50 => "RTX 50",
            GpuFamily::NvidiaOld => "GTX",
            GpuFamily::Rdna2 => "RDNA 2",
            GpuFamily::Rdna3 => "RDNA 3",
            GpuFamily::Rdna4 => "RDNA 4",
            GpuFamily::AmdOther => "Radeon",
            GpuFamily::ArcB => "Arc B",
            GpuFamily::ArcA => "Arc A",
            GpuFamily::IntelOther => "Intel",
            GpuFamily::Unknown => "-",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Display {
    pub width: u32,
    pub height: u32,
    pub refresh_hz: Option<u32>,
    /// Windows HDR is on for this display.
    pub hdr: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WindowsVersion {
    pub build: u32,
    pub ubr: Option<u32>,
    /// `24H2`-style name, when Windows has one.
    pub display: Option<String>,
}

impl WindowsVersion {
    pub fn text(&self) -> String {
        let name = if self.build >= 22000 {
            "Windows 11"
        } else {
            "Windows 10"
        };
        let mut s = format!("{name} build {}", self.build);
        if let Some(u) = self.ubr {
            s.push_str(&format!(".{u}"));
        }
        if let Some(d) = &self.display {
            s.push_str(&format!(" ({d})"));
        }
        s
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Hardware {
    pub gpu: Option<String>,
    pub gpu_vendor: GpuVendor,
    pub gpu_family: GpuFamily,
    /// Dedicated video memory in bytes.
    pub vram: Option<u64>,
    /// The driver's version as DXGI reports it (`32.0.21025.1024`).
    pub driver: Option<String>,
    pub cpu: Option<String>,
    /// Physical cores.
    pub cores: Option<usize>,
    /// Logical processors.
    pub threads: Option<usize>,
    /// Performance and efficiency cores, on a hybrid processor.
    pub hybrid: Option<(usize, usize)>,
    pub cpu_tier: CpuTier,
    /// Installed memory in bytes.
    pub ram: Option<u64>,
    /// How the memory modules sit in the channels, as far as the firmware's
    /// names say.
    pub memory: memory::Layout,
    /// The page file's size in bytes (commit limit minus memory).
    pub pagefile: Option<u64>,
    pub display: Option<Display>,
    pub windows: Option<WindowsVersion>,
    /// Hardware-accelerated GPU scheduling, as Windows' setting has it.
    pub hags: Option<bool>,
    /// The same as the card's driver runs it now (`None`: not known).
    pub hags_live: Option<HagsLive>,
    /// Windows' Developer Mode (it lets programs turn the driver's shader
    /// cache off; the native program says so in its log).
    pub developer_mode: Option<bool>,
    /// The launcher itself runs as administrator.
    pub elevated: bool,
    /// The processor can write the card's memory in place (D3D12 GPU upload
    /// heaps: Resizable BAR / Smart Access Memory on in the firmware, and a
    /// Windows and driver that have them), as a plain D3D12 device on the
    /// card says (`None`: not known, e.g. a Windows whose D3D12 does not
    /// know the question). Without it the native program runs, slower.
    pub card_writes: Option<bool>,
    /// The cards Windows would pick for "High performance" and "Power
    /// saving" (two of them on a laptop with a built-in one).
    pub cards: gpupref::Cards,
}

/// The i18n key of the firmware feature's name on this card's vendor: AMD
/// calls Resizable BAR "Smart Access Memory".
pub fn rebar_name_key(vendor: GpuVendor) -> &'static str {
    match vendor {
        GpuVendor::Amd => "rebar.name.amd",
        _ => "rebar.name.other",
    }
}

/// The how-to for turning it on, by vendor (NVIDIA's driver can also give
/// such memory to the native program: its `nvapi_cvv` row).
pub fn rebar_howto_key(vendor: GpuVendor) -> &'static str {
    match vendor {
        GpuVendor::Amd => "rebar.howto.amd",
        GpuVendor::Nvidia => "rebar.howto.nvidia",
        _ => "rebar.howto.other",
    }
}

/// What the native program's log says of it: its card line
/// (`PC renderer: the card: <name> ...; Can { ..., in_place: true }`).
pub fn card_writes_of(line: &str) -> Option<bool> {
    let at = line.find("PC renderer: the card: ")?;
    let rest = &line[at..];
    let v = &rest[rest.find("in_place: ")? + "in_place: ".len()..];
    if v.starts_with("true") {
        Some(true)
    } else if v.starts_with("false") {
        Some(false)
    } else {
        None
    }
}

/// Hardware-accelerated GPU scheduling as the card's driver has it now.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HagsLive {
    /// The driver can do it.
    pub supported: bool,
    /// It is on now (a change of the setting holds after a restart).
    pub enabled: bool,
}

pub const GIB: u64 = 1024 * 1024 * 1024;

impl Hardware {
    pub fn detect() -> Self {
        let gpu = win::gpu();
        let (cores, hybrid) = win::cores();
        let card_writes = gpu.as_ref().and_then(|g| g.upload);
        let hags_live = gpu.as_ref().and_then(|g| g.hags);
        Self {
            gpu_family: gpu
                .as_ref()
                .map(|g| GpuFamily::from_name(g.vendor, &g.name))
                .unwrap_or_default(),
            gpu_vendor: gpu.as_ref().map(|g| g.vendor).unwrap_or_default(),
            vram: gpu.as_ref().map(|g| g.vram),
            driver: gpu.as_ref().and_then(|g| g.driver.clone()),
            display: gpu.as_ref().and_then(|g| g.display),
            gpu: gpu.map(|g| g.name),
            cpu: win::cpu_name(),
            cores,
            threads: std::thread::available_parallelism().ok().map(|n| n.get()),
            hybrid,
            cpu_tier: CpuFeatures::detect().tier(),
            ram: win::ram(),
            memory: memory::layout(&memory::detect()),
            pagefile: win::pagefile(),
            windows: win::windows_version(),
            hags: win::hags(),
            hags_live,
            developer_mode: win::developer_mode(),
            elevated: is_elevated(),
            card_writes,
            cards: gpupref::cards(),
        }
    }

    /// `AMD Radeon RX 6700 XT · 12 GB` and `Ryzen 5 5500GT · 6 cores / 12
    /// threads`, for headlines.
    pub fn gpu_line(&self) -> Option<String> {
        let name = self.gpu.as_ref()?;
        Some(match self.vram {
            Some(v) => format!("{name} · {}", gib(v)),
            None => name.clone(),
        })
    }

    pub fn cpu_line(&self) -> Option<String> {
        let name = self.cpu.as_ref()?;
        Some(match (self.cores, self.threads) {
            (Some(c), Some(t)) => format!("{name} · {c}C/{t}T"),
            (None, Some(t)) => format!("{name} · {t}T"),
            _ => name.clone(),
        })
    }

    pub fn vram_gb(&self) -> Option<f64> {
        self.vram.map(|v| v as f64 / GIB as f64)
    }
}

/// `12 GB`-style size, rounded to whole gigabytes.
pub fn gib(bytes: u64) -> String {
    format!("{} GB", (bytes as f64 / GIB as f64).round() as u64)
}

/// Free space for the user on the drive holding `path` (`None` when it
/// cannot be read).
pub fn free_space(path: &std::path::Path) -> Option<u64> {
    win::free_space(path)
}

/// The launcher runs with an administrator token. The game must never be
/// started from such a process: an elevated game gets its own, empty GPU
/// shader cache.
pub fn is_elevated() -> bool {
    // A process's token does not change while it runs: read it once.
    static ELEVATED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ELEVATED.get_or_init(win::elevated)
}

/// What DXGI says about the card the engine will use.
struct Gpu {
    name: String,
    vendor: GpuVendor,
    vram: u64,
    driver: Option<String>,
    display: Option<Display>,
    upload: Option<bool>,
    hags: Option<HagsLive>,
}

/// A driver version from DXGI's packed 64-bit form (`a.b.c.d`).
pub fn driver_text(packed: i64) -> String {
    let v = packed as u64;
    format!(
        "{}.{}.{}.{}",
        v >> 48,
        (v >> 32) & 0xFFFF,
        (v >> 16) & 0xFFFF,
        v & 0xFFFF
    )
}

#[cfg(windows)]
mod win {
    use super::{Display, Gpu, GpuVendor, HagsLive, WindowsVersion, driver_text};
    use windows::Win32::System::Registry::{
        HKEY_LOCAL_MACHINE, RRF_RT_REG_DWORD, RRF_RT_REG_SZ, RegGetValueW,
    };
    use windows::core::{PCWSTR, w};

    pub(super) fn gpu() -> Option<Gpu> {
        use windows::Win32::Graphics::Dxgi::{
            CreateDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE, IDXGIDevice, IDXGIFactory1,
        };
        use windows::core::Interface;
        // SAFETY: plain DXGI enumeration; every returned interface is owned.
        unsafe {
            let factory: IDXGIFactory1 = CreateDXGIFactory1().ok()?;
            let mut best: Option<Gpu> = None;
            let mut i = 0;
            while let Ok(adapter) = factory.EnumAdapters1(i) {
                i += 1;
                let Ok(desc) = adapter.GetDesc1() else {
                    continue;
                };
                if desc.Flags & (DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32) != 0 {
                    continue;
                }
                let len = desc
                    .Description
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(desc.Description.len());
                let name = String::from_utf16_lossy(&desc.Description[..len])
                    .trim()
                    .to_string();
                let vram = desc.DedicatedVideoMemory as u64;
                // The card with the most memory is the one the engine will use.
                if best.as_ref().is_some_and(|b| vram <= b.vram) {
                    continue;
                }
                let driver = adapter
                    .CheckInterfaceSupport(&IDXGIDevice::IID)
                    .ok()
                    .map(driver_text);
                best = Some(Gpu {
                    name,
                    vendor: GpuVendor::from_pci(desc.VendorId),
                    vram,
                    driver,
                    display: display(&adapter),
                    upload: upload_heaps(&adapter),
                    hags: hags_live(desc.AdapterLuid),
                });
            }
            // The display may hang off another adapter (a laptop's).
            if let Some(b) = best.as_mut()
                && b.display.is_none()
                && let Ok(first) = factory.EnumAdapters1(0)
            {
                b.display = display(&first);
            }
            if let Some(b) = best.as_ref() {
                let bar = match b.upload {
                    Some(true) => "on",
                    Some(false) => "OFF",
                    None => "not known",
                };
                crate::tools::launchlog::info(
                    "card",
                    &format!(
                        "{} ({} MiB), the processor writes its memory in place (Resizable BAR / Smart Access Memory): {bar}",
                        b.name,
                        b.vram >> 20
                    ),
                );
            }
            best
        }
    }

    /// Whether the processor can write this card's memory in place: D3D12's
    /// GPU upload heaps, asked of a plain device on the adapter (the native
    /// program's own question, `render/cvv.rs`). Nothing is drawn.
    unsafe fn upload_heaps(
        adapter: &windows::Win32::Graphics::Dxgi::IDXGIAdapter1,
    ) -> Option<bool> {
        use windows::Win32::Graphics::Direct3D::D3D_FEATURE_LEVEL_12_0;
        use windows::Win32::Graphics::Direct3D12::{
            D3D12_FEATURE_D3D12_OPTIONS16, D3D12_FEATURE_DATA_D3D12_OPTIONS16, D3D12CreateDevice,
            ID3D12Device,
        };
        // SAFETY: a device on an owned adapter, and one query into our own structure.
        unsafe {
            let mut device: Option<ID3D12Device> = None;
            D3D12CreateDevice(adapter, D3D_FEATURE_LEVEL_12_0, &mut device).ok()?;
            let device = device?;
            let mut said = D3D12_FEATURE_DATA_D3D12_OPTIONS16::default();
            device
                .CheckFeatureSupport(
                    D3D12_FEATURE_D3D12_OPTIONS16,
                    (&raw mut said).cast(),
                    std::mem::size_of_val(&said) as u32,
                )
                .ok()?;
            Some(said.GPUUploadHeapSupported.as_bool())
        }
    }

    /// Whether the card's driver can schedule its own work, and does now
    /// (`D3DKMT_WDDM_2_7_CAPS`: bit 0 supported, bit 1 enabled).
    fn hags_live(luid: windows::Win32::Foundation::LUID) -> Option<HagsLive> {
        use windows::Wdk::Graphics::Direct3D::{
            D3DKMT_CLOSEADAPTER, D3DKMT_OPENADAPTERFROMLUID, D3DKMT_QUERYADAPTERINFO,
            D3DKMT_WDDM_2_7_CAPS, D3DKMTCloseAdapter, D3DKMTOpenAdapterFromLuid,
            D3DKMTQueryAdapterInfo, KMTQAITYPE_WDDM_2_7_CAPS,
        };
        // SAFETY: an adapter handle this opens and closes, and one query into our own structure.
        unsafe {
            let mut open = D3DKMT_OPENADAPTERFROMLUID {
                AdapterLuid: luid,
                hAdapter: 0,
            };
            if D3DKMTOpenAdapterFromLuid(&mut open).is_err() {
                return None;
            }
            let mut caps = D3DKMT_WDDM_2_7_CAPS::default();
            let mut q = D3DKMT_QUERYADAPTERINFO {
                hAdapter: open.hAdapter,
                Type: KMTQAITYPE_WDDM_2_7_CAPS,
                pPrivateDriverData: (&raw mut caps).cast(),
                PrivateDriverDataSize: std::mem::size_of_val(&caps) as u32,
            };
            let asked = D3DKMTQueryAdapterInfo(&mut q).is_ok();
            let _ = D3DKMTCloseAdapter(&D3DKMT_CLOSEADAPTER {
                hAdapter: open.hAdapter,
            });
            let bits = caps.Anonymous.Value;
            asked.then_some(HagsLive {
                supported: bits & 1 != 0,
                enabled: bits & 2 != 0,
            })
        }
    }

    /// The first desktop output of an adapter: size, refresh and HDR.
    unsafe fn display(adapter: &windows::Win32::Graphics::Dxgi::IDXGIAdapter1) -> Option<Display> {
        use windows::Win32::Graphics::Dxgi::Common::DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020;
        use windows::Win32::Graphics::Dxgi::IDXGIOutput6;
        use windows::Win32::Graphics::Gdi::{
            DEVMODEW, ENUM_CURRENT_SETTINGS, EnumDisplaySettingsW,
        };
        use windows::core::Interface;
        // SAFETY: owned interfaces; DEVMODEW has its size set before the call.
        unsafe {
            let output = adapter.EnumOutputs(0).ok()?;
            let o6: IDXGIOutput6 = output.cast().ok()?;
            let d = o6.GetDesc1().ok()?;
            let r = d.DesktopCoordinates;
            let mut mode = DEVMODEW {
                dmSize: std::mem::size_of::<DEVMODEW>() as u16,
                ..Default::default()
            };
            let refresh = EnumDisplaySettingsW(
                PCWSTR(d.DeviceName.as_ptr()),
                ENUM_CURRENT_SETTINGS,
                &mut mode,
            )
            .as_bool()
            .then_some(mode.dmDisplayFrequency)
            .filter(|&hz| hz > 1);
            Some(Display {
                width: (r.right - r.left).unsigned_abs(),
                height: (r.bottom - r.top).unsigned_abs(),
                refresh_hz: refresh,
                hdr: d.ColorSpace == DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020,
            })
        }
    }

    fn reg_string(key: PCWSTR, value: PCWSTR) -> Option<String> {
        let mut buf = [0u16; 256];
        let mut size = (buf.len() * 2) as u32;
        // SAFETY: the buffer and its size in bytes are passed together.
        let status = unsafe {
            RegGetValueW(
                HKEY_LOCAL_MACHINE,
                key,
                value,
                RRF_RT_REG_SZ,
                None,
                Some(buf.as_mut_ptr().cast()),
                Some(&mut size),
            )
        };
        if status.is_err() {
            return None;
        }
        let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        let s = String::from_utf16_lossy(&buf[..len]);
        let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
        (!s.is_empty()).then_some(s)
    }

    fn reg_dword(key: PCWSTR, value: PCWSTR) -> Option<u32> {
        let mut v = 0u32;
        let mut size = 4u32;
        // SAFETY: a u32 and its size are passed together.
        let status = unsafe {
            RegGetValueW(
                HKEY_LOCAL_MACHINE,
                key,
                value,
                RRF_RT_REG_DWORD,
                None,
                Some((&mut v as *mut u32).cast()),
                Some(&mut size),
            )
        };
        status.is_ok().then_some(v)
    }

    pub(super) fn cpu_name() -> Option<String> {
        reg_string(
            w!("HARDWARE\\DESCRIPTION\\System\\CentralProcessor\\0"),
            w!("ProcessorNameString"),
        )
    }

    pub(super) fn windows_version() -> Option<WindowsVersion> {
        let key = w!("SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion");
        let build = reg_string(key, w!("CurrentBuildNumber"))?.parse().ok()?;
        Some(WindowsVersion {
            build,
            ubr: reg_dword(key, w!("UBR")),
            display: reg_string(key, w!("DisplayVersion")),
        })
    }

    pub(super) fn hags() -> Option<bool> {
        match reg_dword(
            w!("SYSTEM\\CurrentControlSet\\Control\\GraphicsDrivers"),
            w!("HwSchMode"),
        ) {
            Some(2) => Some(true),
            Some(1) => Some(false),
            _ => None,
        }
    }

    /// Developer Mode: no value means off.
    pub(super) fn developer_mode() -> Option<bool> {
        Some(
            reg_dword(
                w!("SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\AppModelUnlock"),
                w!("AllowDevelopmentWithoutDevLicense"),
            )
            .is_some_and(|v| v != 0),
        )
    }

    /// Physical cores, and (performance, efficiency) cores when the
    /// processor reports more than one efficiency class.
    pub(super) fn cores() -> (Option<usize>, Option<(usize, usize)>) {
        use windows::Win32::System::SystemInformation::{
            GetLogicalProcessorInformationEx, RelationProcessorCore,
            SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX,
        };
        let mut len = 0u32;
        // SAFETY: the first call asks for the size only.
        let _ = unsafe { GetLogicalProcessorInformationEx(RelationProcessorCore, None, &mut len) };
        if len == 0 {
            return (None, None);
        }
        let mut buf = vec![0u8; len as usize];
        // SAFETY: the buffer is `len` bytes, as the first call asked.
        let ok = unsafe {
            GetLogicalProcessorInformationEx(
                RelationProcessorCore,
                Some(buf.as_mut_ptr().cast()),
                &mut len,
            )
        };
        if ok.is_err() {
            return (None, None);
        }
        let mut classes: Vec<u8> = Vec::new();
        let mut off = 0usize;
        while off + std::mem::size_of::<u32>() * 2 <= len as usize {
            // SAFETY: each record starts at `off` and gives its own size;
            // the read is unaligned-safe.
            let rec = unsafe {
                std::ptr::read_unaligned(
                    buf.as_ptr().add(off) as *const SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX
                )
            };
            if rec.Size == 0 {
                break;
            }
            // SAFETY: RelationProcessorCore records hold the Processor arm.
            classes.push(unsafe { rec.Anonymous.Processor.EfficiencyClass });
            off += rec.Size as usize;
        }
        if classes.is_empty() {
            return (None, None);
        }
        let top = classes.iter().copied().max().unwrap_or(0);
        let low = classes.iter().copied().min().unwrap_or(0);
        let hybrid = (top != low).then(|| {
            let p = classes.iter().filter(|&&c| c == top).count();
            (p, classes.len() - p)
        });
        (Some(classes.len()), hybrid)
    }

    fn memory_status() -> Option<windows::Win32::System::SystemInformation::MEMORYSTATUSEX> {
        use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
        let mut status = MEMORYSTATUSEX {
            dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
            ..Default::default()
        };
        // SAFETY: dwLength is set as the API requires.
        unsafe { GlobalMemoryStatusEx(&mut status) }.ok()?;
        Some(status)
    }

    pub(super) fn ram() -> Option<u64> {
        use windows::Win32::System::SystemInformation::GetPhysicallyInstalledSystemMemory;
        // Installed memory as the firmware reports it (what the user bought);
        // the usable total is the fallback.
        let mut kib = 0u64;
        // SAFETY: the pointer is to a local u64.
        if unsafe { GetPhysicallyInstalledSystemMemory(&mut kib) }.is_ok() && kib > 0 {
            return Some(kib * 1024);
        }
        memory_status().map(|s| s.ullTotalPhys)
    }

    pub(super) fn pagefile() -> Option<u64> {
        let s = memory_status()?;
        Some(s.ullTotalPageFile.saturating_sub(s.ullTotalPhys))
    }

    pub(super) fn free_space(path: &std::path::Path) -> Option<u64> {
        use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
        use windows::core::HSTRING;
        // The nearest folder that exists (the drive root at worst).
        let mut p = path.to_path_buf();
        while !p.exists() {
            p = p.parent()?.to_path_buf();
        }
        let mut free = 0u64;
        // SAFETY: the out pointer is to a local u64; the string outlives the call.
        unsafe { GetDiskFreeSpaceExW(&HSTRING::from(p.as_os_str()), Some(&mut free), None, None) }
            .ok()?;
        Some(free)
    }

    pub(super) fn elevated() -> bool {
        use windows::Win32::Foundation::{CloseHandle, HANDLE};
        use windows::Win32::Security::{
            GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation,
        };
        use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
        let mut token = HANDLE::default();
        // SAFETY: the token handle is closed below; sizes match the struct.
        unsafe {
            if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).is_err() {
                return false;
            }
            let mut e = TOKEN_ELEVATION::default();
            let mut len = 0u32;
            let ok = GetTokenInformation(
                token,
                TokenElevation,
                Some((&mut e as *mut TOKEN_ELEVATION).cast()),
                std::mem::size_of::<TOKEN_ELEVATION>() as u32,
                &mut len,
            );
            let _ = CloseHandle(token);
            ok.is_ok() && e.TokenIsElevated != 0
        }
    }
}

#[cfg(not(windows))]
mod win {
    use super::{Gpu, WindowsVersion};
    pub(super) fn gpu() -> Option<Gpu> {
        None
    }
    pub(super) fn cpu_name() -> Option<String> {
        None
    }
    pub(super) fn windows_version() -> Option<WindowsVersion> {
        None
    }
    pub(super) fn hags() -> Option<bool> {
        None
    }
    pub(super) fn developer_mode() -> Option<bool> {
        None
    }
    pub(super) fn cores() -> (Option<usize>, Option<(usize, usize)>) {
        (None, None)
    }
    pub(super) fn ram() -> Option<u64> {
        None
    }
    pub(super) fn pagefile() -> Option<u64> {
        None
    }
    pub(super) fn free_space(_: &std::path::Path) -> Option<u64> {
        None
    }
    pub(super) fn elevated() -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn families_are_read_from_card_names() {
        let f = GpuFamily::from_name;
        assert_eq!(f(GpuVendor::Amd, "AMD Radeon RX 6700 XT"), GpuFamily::Rdna2);
        assert_eq!(
            f(GpuVendor::Amd, "AMD Radeon RX 7900 XTX"),
            GpuFamily::Rdna3
        );
        assert_eq!(f(GpuVendor::Amd, "AMD Radeon RX 9070 XT"), GpuFamily::Rdna4);
        assert_eq!(
            f(GpuVendor::Amd, "AMD Radeon(TM) Graphics"),
            GpuFamily::AmdOther
        );
        assert_eq!(
            f(GpuVendor::Nvidia, "NVIDIA GeForce RTX 4070 SUPER"),
            GpuFamily::Rtx40
        );
        assert_eq!(
            f(GpuVendor::Nvidia, "NVIDIA GeForce RTX 5090"),
            GpuFamily::Rtx50
        );
        assert_eq!(
            f(GpuVendor::Nvidia, "NVIDIA GeForce GTX 1080 Ti"),
            GpuFamily::NvidiaOld
        );
        assert_eq!(
            f(GpuVendor::Intel, "Intel(R) Arc(TM) B580 Graphics"),
            GpuFamily::ArcB
        );
        assert_eq!(
            f(GpuVendor::Intel, "Intel(R) Arc(TM) A770 Graphics"),
            GpuFamily::ArcA
        );
        // The engine recommender's own cases (`settings/recommend.rs`).
        use GpuVendor::{Amd, Intel, Nvidia};
        for (v, name, want) in [
            (Nvidia, "NVIDIA GeForce RTX 2070 SUPER", GpuFamily::Rtx20),
            (Nvidia, "NVIDIA GeForce RTX 3060 Ti", GpuFamily::Rtx30),
            (
                Nvidia,
                "NVIDIA GeForce RTX 4060 Laptop GPU",
                GpuFamily::Rtx40,
            ),
            (Nvidia, "NVIDIA GeForce RTX 5070 Ti", GpuFamily::Rtx50),
            (Nvidia, "NVIDIA RTX 2000 Ada Generation", GpuFamily::Rtx40),
            (Nvidia, "NVIDIA RTX A2000", GpuFamily::Rtx30),
            (
                Nvidia,
                "NVIDIA GeForce GTX 1660 SUPER",
                GpuFamily::NvidiaOld,
            ),
            (Amd, "AMD Radeon RX 7800 XT", GpuFamily::Rdna3),
            (Amd, "AMD Radeon RX 5700 XT", GpuFamily::AmdOther),
            (Amd, "AMD Radeon RX 580 Series", GpuFamily::AmdOther),
            (Intel, "Intel(R) UHD Graphics 770", GpuFamily::IntelOther),
        ] {
            assert_eq!(f(v, name), want, "{name}");
        }
        assert!(GpuFamily::Rdna2.supported() && !GpuFamily::ArcA.supported());
        assert_eq!(GpuVendor::from_pci(0x1002), GpuVendor::Amd);
        assert_eq!(GpuVendor::from_pci(0x10DE), GpuVendor::Nvidia);
    }

    #[test]
    fn sizes_and_versions_read_well() {
        assert_eq!(gib(24 * GIB - 300 * 1024 * 1024), "24 GB");
        let packed: i64 = (32 << 48) | (21025 << 16) | 1024;
        assert_eq!(driver_text(packed), "32.0.21025.1024");
        let w = WindowsVersion {
            build: 26200,
            ubr: Some(7462),
            display: Some("25H2".into()),
        };
        assert_eq!(w.text(), "Windows 11 build 26200.7462 (25H2)");
        let hw = Hardware {
            gpu: Some("Card".into()),
            vram: Some(12 * GIB),
            cpu: Some("Chip".into()),
            cores: Some(6),
            threads: Some(12),
            ..Default::default()
        };
        assert_eq!(hw.gpu_line().unwrap(), "Card · 12 GB");
        assert_eq!(hw.cpu_line().unwrap(), "Chip · 6C/12T");
        // Detection never panics, whatever this machine has.
        let _ = Hardware::detect();
    }
}
