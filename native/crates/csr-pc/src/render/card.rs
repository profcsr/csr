//! The card this renderer draws with (`docs/PC_RENDER.md`, "The card"): which one, what it has to be able to do, its device.
//!
//! A console has one chip, and the game was built for it. A PC has any card or several, so what the game takes for granted is asked here, once and
//! before anything is made: a card that is not enough is named together with all it lacks.
use std::collections::BTreeMap;
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use windows::Win32::Graphics::Direct3D::D3D_FEATURE_LEVEL_12_0;
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::core::{Interface, PCSTR};

use super::{crash, cvv, driver_profile, sampler_places};
use crate::d3d::err;

/// What this renderer cannot do without, as far as a device says it can.
#[derive(Clone, Copy, Debug, Default)]
struct Can {
    /// Shader models, 0x66 and so on; the tiers of the rest.
    model: i32,
    binding: i32,
    tiles: i32,
    mesh: i32,
    rays: i32,
    barriers: bool,
    /// The processor writes the card's own memory in place (Resizable BAR); without it the renderer runs on ordinary memory ([`cvv::shared`]).
    in_place: bool,
}

/// What the device says about one group of what it can; noughts if it does not know the group.
///
/// # Safety
/// `T` is the structure for `group`.
unsafe fn asked<T: Default>(device: &ID3D12Device, group: D3D12_FEATURE) -> T {
    let mut said = T::default();
    // SAFETY: the caller's: a structure of the size the query writes.
    let known = unsafe { device.CheckFeatureSupport(group, (&raw mut said).cast(), size_of::<T>() as u32) }.is_ok();
    if known { said } else { T::default() }
}

impl Can {
    fn of(device: &ID3D12Device, vendor: u32) -> Can {
        // (This one says how much of what it is asked for there is.)
        let mut model = D3D12_FEATURE_DATA_SHADER_MODEL { HighestShaderModel: D3D_SHADER_MODEL_6_6 };
        // SAFETY: plain queries, each with the structure it is for.
        unsafe {
            let known = device.CheckFeatureSupport(D3D12_FEATURE_SHADER_MODEL, (&raw mut model).cast(), size_of_val(&model) as u32).is_ok();
            let plain: D3D12_FEATURE_DATA_D3D12_OPTIONS = asked(device, D3D12_FEATURE_D3D12_OPTIONS);
            Can {
                model: if known { model.HighestShaderModel.0 } else { 0 },
                binding: plain.ResourceBindingTier.0,
                tiles: plain.TiledResourcesTier.0,
                mesh: asked::<D3D12_FEATURE_DATA_D3D12_OPTIONS7>(device, D3D12_FEATURE_D3D12_OPTIONS7).MeshShaderTier.0,
                rays: asked::<D3D12_FEATURE_DATA_D3D12_OPTIONS5>(device, D3D12_FEATURE_D3D12_OPTIONS5).RaytracingTier.0,
                barriers: asked::<D3D12_FEATURE_DATA_D3D12_OPTIONS12>(device, D3D12_FEATURE_D3D12_OPTIONS12).EnhancedBarriersSupported.as_bool(),
                in_place: cvv::there(device, vendor),
            }
        }
    }

    fn lacks(&self) -> Vec<&'static str> {
        [
            (self.model >= D3D_SHADER_MODEL_6_6.0, "programs of shader model 6.6"),
            (self.binding >= D3D12_RESOURCE_BINDING_TIER_3.0, "room for a million views at once (resource binding tier 3)"),
            (self.tiles >= D3D12_TILED_RESOURCES_TIER_2.0, "memory filled in piece by piece (tiled resources tier 2)"),
            (self.mesh >= D3D12_MESH_SHADER_TIER_1.0, "mesh shaders"),
            (self.rays >= D3D12_RAYTRACING_TIER_1_1.0, "ray tracing out of ordinary programs (DXR 1.1)"),
            (self.barriers, "enhanced barriers"),
        ]
        .into_iter()
        .filter(|(can, _)| !can)
        .map(|(_, what)| what)
        .collect()
    }
}

/// The card's device and the queue for graphics, once [`make`] has made them, and the bytes of memory it has.
pub(super) struct Card {
    pub(super) device: ID3D12Device,
    pub(super) graphics: ID3D12CommandQueue,
    pub(super) memory: u64,
    /// Whose card it is (PCI vendor id).
    pub(super) vendor: u32,
    /// Its name, as Windows gives it.
    pub(super) name: String,
    /// Which of AMD's architectures, if it is one of theirs ([`arch_of`]).
    #[allow(dead_code, reason = "read by the kinds of programs of the translator's phase; the log has it now")]
    pub(super) arch: Arch,
    /// (Kept, so that the samplers keep their places.)
    _samplers: Vec<ID3D12RootSignature>,
}

static CARD: OnceLock<Card> = OnceLock::new();

pub(super) fn get() -> Option<&'static Card> {
    CARD.get()
}

/// AMD's PCI vendor id.
pub(super) const AMD: u32 = 0x1002;

/// Which of AMD's architectures a card is of: what fixes for its compiler it takes, and later what kind of programs are made for it. (Larp's
/// `amd_arch_for`, with its table of device ids.)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Arch {
    /// RX 6000.
    Rdna2,
    /// RX 7000, PRO W7000.
    Rdna3,
    /// RX 9000, AI PRO R9000.
    Rdna4,
    /// Another vendor's card, or one of AMD's this program does not know: it takes no fix that goes by the architecture.
    Other,
}

impl Arch {
    /// For the log and for kinds of programs.
    pub(crate) fn name(self) -> &'static str {
        match self {
            Arch::Rdna2 => "rdna2",
            Arch::Rdna3 => "rdna3",
            Arch::Rdna4 => "rdna4",
            Arch::Other => "other",
        }
    }
}

/// The architecture of AMD's card with PCI device id `device`, by the table of ids; else by its name (`RX 7xxx`, `PRO W7xxx`: RDNA3; `RX 9xxx`,
/// `AI PRO R9xxx`: RDNA4). RDNA2 only by its id: all of those are known. Beside it, whether the name decided.
pub(crate) fn arch_of(vendor: u32, device: u32, name: &str) -> (Arch, bool) {
    if vendor != AMD {
        return (Arch::Other, false);
    }
    let by_id = match device {
        0x73F0 => Arch::Rdna3,
        0x73A0..=0x73FF | 0x7420..=0x743F => Arch::Rdna2,
        0x7440..=0x749F | 0x15BF | 0x15C8 | 0x1900 | 0x1901 | 0x150E | 0x1586 | 0x1114 => Arch::Rdna3,
        0x7550..=0x755F | 0x7590..=0x759F => Arch::Rdna4,
        _ => Arch::Other,
    };
    if by_id != Arch::Other {
        return (by_id, false);
    }
    let name = name.to_ascii_uppercase();
    for prefix in ["RX ", "AI PRO R", "PRO W"] {
        let mut from = 0;
        while let Some(at) = name[from..].find(prefix) {
            let digits: String = name[from + at + prefix.len()..].chars().take_while(char::is_ascii_digit).collect();
            match (digits.len(), digits.as_bytes().first()) {
                (4, Some(b'9')) => return (Arch::Rdna4, true),
                (4, Some(b'7')) => return (Arch::Rdna3, true),
                _ => {}
            }
            from += at + prefix.len();
        }
    }
    (Arch::Other, false)
}

/// The card's architecture ([`Arch::Other`] before there is one).
#[allow(dead_code, reason = "for the kinds of programs of the translator's phase")]
pub(crate) fn arch() -> Arch {
    get().map_or(Arch::Other, |c| c.arch)
}

/// Whether the device is of an AMD card. (False before there is one.)
pub(super) fn amd() -> bool {
    get().is_some_and(|c| c.vendor == AMD)
}

/// Whether `device` is of an AMD card: what [`Card`] says once it is the card's, else what DXGI says of its adapter (for whoever has a
/// device before, or beside, the card). The one place the renderer tells AMD's cards by a device.
pub(super) fn is_amd(device: &ID3D12Device) -> bool {
    if let Some(c) = get()
        && c.device == *device
    {
        return c.vendor == AMD;
    }
    // SAFETY: plain queries.
    unsafe {
        let of = |f: IDXGIFactory4| f.EnumAdapterByLuid::<IDXGIAdapter1>(device.GetAdapterLuid())?.GetDesc1();
        CreateDXGIFactory1().and_then(of).is_ok_and(|d| d.VendorId == AMD)
    }
}

/// What this process has of the card's own memory, and how much it may have: what Windows gives it (beyond that, some of it is put
/// away elsewhere), or less if the player says so ([`super::limit`]).
pub(super) fn memory_used() -> Option<[u64; 2]> {
    memory_of(DXGI_MEMORY_SEGMENT_GROUP_LOCAL).map(|[used, room]| [used, super::limit::of(room)])
}

/// So much of what Windows gives us is left free, or the card's memory is short.
const SHORT: u64 = 768 << 20;
static IS_SHORT: AtomicBool = AtomicBool::new(false);

/// A frame ended: whether the card's memory is short is looked at anew.
pub(super) fn look() {
    IS_SHORT.store(memory_used().is_some_and(|[used, room]| used + SHORT > room), Relaxed);
    super::vram_reserve::tick(); // csr
}

/// Whether the card's memory is short: what is only kept for the next one who might want it goes back at once then.
pub(super) fn short() -> bool {
    IS_SHORT.load(Relaxed)
}

/// What is kept for so long with nothing in it is not wanted any more.
const KEPT: Duration = Duration::from_secs(5);

/// Whether memory nothing has been in since then goes back to the card. (By the clock and not by frames alone: those are longest when there is not
/// enough memory.)
pub(super) fn is_done_with(since: Instant) -> bool {
    short() || since.elapsed() >= KEPT
}

/// This memory of the card's is to stay there when there is not enough for everybody. Windows puts away what counts least, and what it put away lies
/// in ordinary memory then, which the card reads fifty times slower, long after there is room again. By itself it holds textures that are drawn to
/// above all the rest; what a frame cannot do without comes to them or above them (`above`), and the textures of the files are the first to go.
pub(super) fn stays(device: &ID3D12Device, heap: &ID3D12Heap, above: bool) {
    let how = if above { D3D12_RESIDENCY_PRIORITY_MAXIMUM } else { D3D12_RESIDENCY_PRIORITY_HIGH };
    // SAFETY: a live heap; both lists live for the call. (If it fails the heap counts as others do.)
    let _ = unsafe { device.cast::<ID3D12Device1>().and_then(|d| d.SetResidencyPriority(1, &heap.cast().ok(), &how)) };
}

/// The bytes in the card's memory, how many there is room for, and how many lie beside it: ordinary memory the card reads, slowly. Some are there on
/// purpose, and what was put away for want of room comes on top.
pub(super) fn memory() -> Option<[u64; 3]> {
    let ([used, room], [beside, _]) = (memory_used()?, memory_of(DXGI_MEMORY_SEGMENT_GROUP_NON_LOCAL)?);
    Some([used, room, beside])
}

/// The same in a few words, for the log.
pub(super) fn memory_line([used, room, beside]: [u64; 3]) -> String {
    format!("{} of {} MiB on the card, {} beside it", used >> 20, room >> 20, beside >> 20)
}

/// What this process has of one kind of memory, and what Windows gives it.
fn memory_of(kind: DXGI_MEMORY_SEGMENT_GROUP) -> Option<[u64; 2]> {
    static ADAPTER: OnceLock<Option<IDXGIAdapter3>> = OnceLock::new();
    let device = &get()?.device;
    // SAFETY: plain creations and questions.
    let adapter = ADAPTER.get_or_init(|| unsafe {
        let factory: IDXGIFactory4 = CreateDXGIFactory2(DXGI_CREATE_FACTORY_FLAGS(0)).ok()?;
        factory.EnumAdapterByLuid(device.GetAdapterLuid()).ok()
    });
    let mut said = DXGI_QUERY_VIDEO_MEMORY_INFO::default();
    // SAFETY: as above.
    unsafe { adapter.as_ref()?.QueryVideoMemoryInfo(0, kind, &mut said) }.ok()?;
    Some([said.CurrentUsage, said.Budget])
}

/// The cards of this PC, the one Windows (or the player, in its settings) wants for a game first.
fn cards() -> Result<Vec<(IDXGIAdapter1, DXGI_ADAPTER_DESC1)>, String> {
    // SAFETY: plain creations and queries.
    unsafe {
        let factory: IDXGIFactory6 = CreateDXGIFactory2(DXGI_CREATE_FACTORY_FLAGS(0)).map_err(err("the list of graphics cards"))?;
        let all = (0..).map_while(|i| factory.EnumAdapterByGpuPreference::<IDXGIAdapter1>(i, DXGI_GPU_PREFERENCE_HIGH_PERFORMANCE).ok());
        Ok(all
            .filter_map(|card| card.GetDesc1().ok().map(|said| (card, said)))
            // (Windows lists a program that draws on the processor among them.)
            .filter(|(_, said)| said.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 == 0)
            .collect())
    }
}

/// The card the player chose, by its number among [`listed`]; nought: none.
static CHOSEN: AtomicUsize = AtomicUsize::new(0);
/// The same for another process that is to use the same one.
pub(super) const CHOSEN_BY: &str = "HUSTLER_ADAPTER";

pub(super) fn choose(which: Option<usize>) {
    CHOSEN.store(which.unwrap_or(0), Relaxed);
}

/// What another process is told of it.
pub(super) fn chosen() -> Option<String> {
    Some(CHOSEN.load(Relaxed)).filter(|&n| n > 0).map(|n| format!("#{n}"))
}

/// Of cards with these names and this much memory, the places of those a player can choose: each name once, and none that has next to nothing of its
/// own while another has. (From an earlier fork's `adapter.rs`, GPL-3.0-or-later; see NOTICE.md.)
fn listed(cards: &[(String, u64)]) -> Vec<usize> {
    const ENOUGH: u64 = 2 << 30;
    let first = |i: usize| cards[..i].iter().all(|(name, _)| *name != cards[i].0);
    let large: Vec<_> = (0..cards.len()).filter(|&i| cards[i].1 >= ENOUGH && first(i)).collect();
    if large.is_empty() { (0..cards.len()).filter(|&i| first(i)).collect() } else { large }
}

fn named(cards: &[(IDXGIAdapter1, DXGI_ADAPTER_DESC1)]) -> Vec<(String, u64)> {
    cards.iter().map(|(_, said)| (name_of(said), said.DedicatedVideoMemory as u64)).collect()
}

fn name_of(said: &DXGI_ADAPTER_DESC1) -> String {
    String::from_utf16_lossy(&said.Description).trim_end_matches('\0').to_owned()
}

pub(super) fn names() -> Vec<String> {
    let all = cards().map(|cards| named(&cards)).unwrap_or_default();
    listed(&all).into_iter().map(|i| all[i].0.clone()).collect()
}

/// The cards in the order they are tried: the chosen one first.
fn in_turn() -> Result<Vec<(IDXGIAdapter1, DXGI_ADAPTER_DESC1)>, String> {
    let mut all = cards()?;
    // (The process that compiles has no settings: it is told.)
    let told = || std::env::var(CHOSEN_BY).ok()?.trim().trim_start_matches('#').parse().ok();
    let which = Some(CHOSEN.load(Relaxed)).filter(|&n| n > 0).or_else(told);
    if let Some(which) = which {
        let place = which.checked_sub(1).and_then(|n| listed(&named(&all)).get(n).copied());
        match place {
            Some(i) => all[..=i].rotate_right(1),
            None => tracing::warn!("PC renderer: there is no card #{which} on this PC: Windows' choice draws"),
        }
    }
    Ok(all)
}

/// What is to watch over the device has to be there before it: the debug layer (`HUSTLER_D3D12_DEBUG`) and the record of what the card was at when
/// it stopped (`HUSTLER_D3D12_DRED`, [`crash`]). Both cost speed.
///
/// With the debug layer, objects get names of their own (which the record of a lost device tells). `HUSTLER_D3D12_DEBUG=gbv` has the card check
/// what programs do as well (GPU-based validation: views out of the heap, views never written, views of the wrong kind), without following the
/// states of resources, and the queues' work in step with that; much slower still.
fn watched() {
    // SAFETY: plain calls, before there is a device.
    unsafe {
        if let Some(how) = std::env::var_os("HUSTLER_D3D12_DEBUG") {
            let mut layer: Option<ID3D12Debug> = None;
            match D3D12GetDebugInterface(&mut layer) {
                Ok(()) => layer.iter().for_each(|l| {
                    l.EnableDebugLayer();
                    if let Ok(named) = l.cast::<ID3D12Debug5>() {
                        named.SetEnableAutoName(true);
                    }
                    if how.eq_ignore_ascii_case("gbv") {
                        match l.cast::<ID3D12Debug3>() {
                            Ok(checks) => {
                                checks.SetEnableGPUBasedValidation(true);
                                checks.SetEnableSynchronizedCommandQueueValidation(true);
                                checks.SetGPUBasedValidationFlags(D3D12_GPU_BASED_VALIDATION_FLAGS_DISABLE_STATE_TRACKING);
                                tracing::warn!("PC renderer: the card checks what programs do (HUSTLER_D3D12_DEBUG=gbv): very slow");
                            }
                            Err(e) => tracing::warn!(error = %e, "PC renderer: the debug layer cannot check programs on the card (HUSTLER_D3D12_DEBUG=gbv)"),
                        }
                    }
                }),
                Err(e) => tracing::warn!(error = %e, "PC renderer: there is no debug layer of Direct3D on this PC (HUSTLER_D3D12_DEBUG)"),
            }
        }
        if crash::watched() {
            let mut record: Option<ID3D12DeviceRemovedExtendedDataSettings> = None;
            match D3D12GetDebugInterface(&mut record) {
                Ok(()) => record.iter().for_each(|r| {
                    if crash::on() {
                        r.SetAutoBreadcrumbsEnablement(D3D12_DRED_ENABLEMENT_FORCED_ON);
                    }
                    r.SetPageFaultEnablement(D3D12_DRED_ENABLEMENT_FORCED_ON);
                }),
                Err(e) => tracing::warn!(error = %e, "PC renderer: there is no record of what the card does (HUSTLER_D3D12_DRED)"),
            }
        }
    }
}

/// A message of the debug layer's without its numbers: one says the same of many objects.
fn kind(text: &str) -> String {
    let number = |word: &str| word.starts_with("0x") || word.bytes().all(|c| c.is_ascii_digit());
    text.split(|c: char| !c.is_ascii_alphanumeric()).filter(|word| !number(word)).collect::<Vec<_>>().join(" ")
}

/// What the debug layer says goes into the log: what it says of many objects for the first two of them, and so many different things at the most.
fn hear(device: &ID3D12Device) {
    const TIMES: usize = 2;
    const KINDS: usize = 500;
    unsafe extern "system" fn said(_: D3D12_MESSAGE_CATEGORY, severity: D3D12_MESSAGE_SEVERITY, id: D3D12_MESSAGE_ID, text: PCSTR, _: *mut c_void) {
        static HEARD: Mutex<BTreeMap<(i32, String), usize>> = Mutex::new(BTreeMap::new());
        if severity.0 > D3D12_MESSAGE_SEVERITY_WARNING.0 {
            return;
        }
        // SAFETY: the layer's text, there until this returns.
        let text = unsafe { text.to_string() }.unwrap_or_default();
        let mut heard = HEARD.lock().unwrap_or_else(PoisonError::into_inner);
        let kinds = heard.len();
        let times = heard.entry((id.0, kind(&text))).or_default();
        *times += 1;
        if *times <= TIMES && kinds < KINDS {
            drop(heard);
            // (It also has something to say while a thread goes, which can write no log any more.)
            let _ = std::panic::catch_unwind(|| tracing::warn!("PC renderer: Direct3D's debug layer ({}): {text}", id.0));
        }
    }
    if std::env::var_os("HUSTLER_D3D12_DEBUG").is_some()
        && let Ok(messages) = device.cast::<ID3D12InfoQueue1>()
    {
        let mut kept = 0;
        // SAFETY: a function that is always there.
        let heard = unsafe { messages.RegisterMessageCallback(Some(said), D3D12_MESSAGE_CALLBACK_FLAG_NONE, std::ptr::null_mut(), &mut kept) };
        tracing::info!("PC renderer: Direct3D's debug layer watches{}", if heard.is_ok() { "; what it says stands here" } else { "" });
    }
}

/// `D3D12_ERROR_INVALID_REDIST`: the runtime that the program names is not where it says.
const NO_RUNTIME: i32 = 0x887E_0003_u32 as i32;

fn device_of(card: &IDXGIAdapter1) -> Result<ID3D12Device, String> {
    let mut device: Option<ID3D12Device> = None;
    // SAFETY: a plain creation.
    unsafe { D3D12CreateDevice(card, D3D_FEATURE_LEVEL_12_0, &mut device) }.map_err(|e| {
        let why = err("no Direct3D 12 device")(e.clone());
        // (The program names the runtime it wants: `system::program`.)
        if e.code().0 == NO_RUNTIME { format!("{why} (the folder D3D12 with Microsoft's D3D12Core.dll belongs beside the program)") } else { why }
    })?;
    device.ok_or_else(|| "no Direct3D 12 device".into())
}

/// Makes the device of the first card that can do all it takes. An error says what each card lacks. Call once.
pub(super) fn make() -> Result<(), String> {
    watched();
    let mut refused = Vec::new();
    for (card, said) in in_turn()? {
        let name = name_of(&said);
        if said.VendorId == driver_profile::NVIDIA {
            driver_profile::ask_for_room();
        }
        let device = match device_of(&card) {
            Ok(device) => device,
            Err(why) => {
                refused.push(format!("{name}: {why}"));
                continue;
            }
        };
        let can = Can::of(&device, said.VendorId);
        let lacks = can.lacks();
        if !lacks.is_empty() {
            refused.push(format!("{name} does not have {}", lacks.join(", ")));
            continue;
        }
        hear(&device);
        // (What the game's heaps are made of is opened from here on, before the game has it.)
        crate::system::pieces::open_with(&device)?;
        // (Before anything else is made with the device.)
        let samplers = sampler_places::take(&device)?;
        // SAFETY: plain creations and queries.
        let (graphics, driver) = unsafe {
            let graphics: ID3D12CommandQueue = device
                .CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC { Type: D3D12_COMMAND_LIST_TYPE_DIRECT, ..Default::default() })
                .map_err(err("the queue for graphics"))?;
            crash::name(&graphics, "graphics");
            (graphics, card.CheckInterfaceSupport(&IDXGIDevice::IID).unwrap_or(0) as u64)
        };
        let version: Vec<_> = (0..4).rev().map(|i| (driver >> (16 * i) & 0xffff).to_string()).collect();
        let (arch, by_name) = arch_of(said.VendorId, said.DeviceId, &name);
        let arch_line = if said.VendorId != AMD {
            String::new()
        } else {
            format!(", {}{}", arch.name(), if by_name { " (by its name)" } else { "" })
        };
        tracing::info!("PC renderer: the card: {name}{arch_line}, {} MiB, driver {}; {can:x?}", said.DedicatedVideoMemory >> 20, version.join("."));
        cvv::say(&device, said.VendorId);
        super::drivercache::start(said.VendorId == driver_profile::NVIDIA);
        let _ = CARD.set(Card { device, graphics, memory: said.DedicatedVideoMemory as u64, vendor: said.VendorId, name, arch, _samplers: samplers });
        return Ok(());
    }
    Err(if refused.is_empty() { "this PC has no graphics card".into() } else { refused.join("; ") })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_card_that_is_not_enough_is_told_all_it_lacks() {
        assert_eq!(Can::default().lacks().len(), 6);
        let enough = Can { model: 0x66, binding: 3, tiles: 2, mesh: 10, rays: 11, barriers: true, in_place: true };
        assert_eq!(enough.lacks(), Vec::<&str>::new());
        // (Without Resizable BAR it runs on ordinary memory.)
        assert_eq!(Can { rays: 10, in_place: false, ..enough }.lacks().iter().map(|l| &l[..6]).collect::<Vec<_>>(), ["ray tr"]);
    }

    #[test]
    fn amds_cards_are_told_apart_by_their_id_else_their_name() {
        assert_eq!(arch_of(AMD, 0x73df, "AMD Radeon RX 6700 XT"), (Arch::Rdna2, false));
        // (The id decides over the name.)
        assert_eq!(arch_of(AMD, 0x73df, "AMD Radeon RX 9070 XT"), (Arch::Rdna2, false));
        assert_eq!(arch_of(AMD, 0x73f0, "AMD Radeon RX 7600M XT"), (Arch::Rdna3, false));
        assert_eq!(arch_of(AMD, 0x744c, "AMD Radeon RX 7900 XTX"), (Arch::Rdna3, false));
        assert_eq!(arch_of(AMD, 0x7550, "AMD Radeon RX 9070 XT"), (Arch::Rdna4, false));
        assert_eq!(arch_of(AMD, 0x7560, "AMD Radeon RX 9050"), (Arch::Rdna4, true));
        assert_eq!(arch_of(AMD, 0x7560, "AMD Radeon AI PRO R9700"), (Arch::Rdna4, true));
        assert_eq!(arch_of(AMD, 0x74a0, "AMD Radeon PRO W7900"), (Arch::Rdna3, true));
        assert_eq!(arch_of(AMD, 0x1681, "AMD Radeon(TM) Graphics"), (Arch::Other, false));
        assert_eq!(arch_of(AMD, 0x7300, "AMD Radeon RX 6800"), (Arch::Other, false));
        assert_eq!(arch_of(AMD, 0x731f, "AMD Radeon RX 5700 XT"), (Arch::Other, false));
        assert_eq!(arch_of(AMD, 0x1900, "AMD Radeon 780M"), (Arch::Rdna3, false));
        assert_eq!(arch_of(AMD, 0x1234, "AMD Radeon RX 790"), (Arch::Other, false));
        // Another vendor's card has none, whatever its id or name.
        assert_eq!(arch_of(0x10de, 0x7550, "RX 9070"), (Arch::Other, false));
    }

    #[test]
    fn a_player_chooses_among_real_cards() {
        let of = |all: &[(&str, u64)]| listed(&all.iter().map(|&(name, gib)| (name.to_owned(), gib << 30)).collect::<Vec<_>>());
        assert_eq!(of(&[("large", 16), ("in the processor", 0), ("small", 8), ("large", 16)]), [0, 2]);
        assert_eq!(of(&[("in the processor", 0)]), [0]);
        assert!(of(&[]).is_empty());
    }

    #[test]
    fn what_is_said_of_many_objects_is_one_kind() {
        let said = |object, slot| kind(&format!("ID3D12Device::CreateView: Resource (0x{object:016X}:'window {object:#x}') in slot {slot} is no 2D texture"));
        assert_eq!(said(0x255_B8B8_5D10_u64, 7), said(0x9, 341_573));
        assert_ne!(said(9, 7), kind("ID3D12Device::CreateView: Resource (0x9:'window 0x9') in slot 7 is no 3D texture"));
    }

    #[test]
    fn the_card_the_tests_draw_with_is_enough() {
        if crate::render::testgpu::Gpu::get().is_none() {
            return;
        }
        let all = cards().unwrap();
        let enough = all.iter().any(|(card, _)| device_of(card).is_ok_and(|device| Can::of(&device, 0).lacks().is_empty()));
        assert!(enough, "{:?}", all.iter().map(|(card, _)| device_of(card).map(|d| Can::of(&d, 0))).collect::<Vec<_>>());
    }
}
