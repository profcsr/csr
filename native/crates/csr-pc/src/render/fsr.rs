//! AMD's FSR in the place of the engine's upscaler: the engine's calls ([`super::dlss`]) passed on to AMD's library for the PC, whose descriptions
//! are the same (`ffx_api.h`, `ffx_upscale.h`), with the console's device, list and textures replaced by ours.
//!
//! The library is loaded from a folder and called through its exports; nothing of it is in this program. It records with the older kind of barriers
//! and wants what it reads and writes as compute programs do: so every texture leaves home for the layout those barriers know for that, and comes
//! back behind it. From an earlier fork's `ffx.rs` and `fsr.rs` (GPL-3.0-or-later; see NOTICE.md).
use std::ffi::{CStr, c_void};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::*};

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::core::Interface;

const LIBRARY: &str = "amd_fidelityfx_loader_dx12.dll";
const UPSCALER: &str = "amd_fidelityfx_upscaler_dx12.dll";

static OWN: AtomicBool = AtomicBool::new(false);

/// The player wants an upscaler of their own in the place of AMD's. Counts at the start.
pub(crate) fn ask_own(on: bool) {
    OWN.store(on, Relaxed);
}

/// AMD's folder with the player's upscaler (`home`\fsr4-int8) in the place of AMD's: a copy, `home`\amd-fidelityfx-int8.
fn with_own(home: &Path, amd: &Path) -> Result<PathBuf, String> {
    let theirs = home.join("fsr4-int8").join(UPSCALER);
    if !theirs.is_file() {
        return Err(format!("{} is not there", theirs.display()));
    }
    let made = home.join("amd-fidelityfx-int8");
    let copy = |from: &Path, to: &Path| -> std::io::Result<()> {
        // (What is the same already may be in use by another program.)
        let bytes = std::fs::read(from)?;
        if std::fs::read(to).is_ok_and(|b| b == bytes) { Ok(()) } else { std::fs::write(to, bytes) }
    };
    let fill = || -> std::io::Result<()> {
        std::fs::create_dir_all(&made)?;
        for entry in std::fs::read_dir(amd)? {
            let entry = entry?;
            let name = entry.file_name();
            if entry.file_type()?.is_file() && !name.to_string_lossy().eq_ignore_ascii_case(UPSCALER) {
                copy(&entry.path(), &made.join(name))?;
            }
        }
        copy(&theirs, &made.join(UPSCALER))
    };
    fill().map_err(|e| format!("{} is not made: {e}", made.display()))?;
    Ok(made)
}

const VERSIONS: u64 = 4;
const PROVIDER: u64 = 6;
pub(super) const BACKEND: u64 = 2;
const CREATE: u64 = 0x1_0000;
const VERSION: u64 = 0x1_000B;

/// Every description begins with its kind and the next one of its chain.
#[repr(C)]
#[derive(Clone, Copy)]
pub(super) struct Header {
    pub(super) kind: u64,
    pub(super) next: *mut Header,
}

pub(super) const fn alone(kind: u64) -> Header {
    Header { kind, next: std::ptr::null_mut() }
}

#[repr(C)]
pub(super) struct Backend {
    pub(super) header: Header,
    pub(super) device: *mut c_void,
}

#[repr(C)]
struct Version {
    header: Header,
    version: u32,
}

#[repr(C)]
struct Versions {
    header: Header,
    of: u64,
    device: *mut c_void,
    count: *mut u64,
    ids: *mut u64,
    names: *mut *const i8,
}

#[repr(C)]
struct Provider {
    header: Header,
    id: u64,
    name: *const i8,
}

type Message = unsafe extern "C" fn(kind: u32, text: *const u16);

#[repr(C)]
#[derive(Clone, Copy)]
struct Create {
    header: Header,
    flags: u32,
    most: [u32; 2],
    output: [u32; 2],
    message: Option<Message>,
}

/// A texture in a description.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Named {
    resource: *mut c_void,
    kind: u32,
    format: u32,
    width: u32,
    height: u32,
    depth: u32,
    levels: u32,
    flags: u32,
    usage: u32,
    state: u32,
}

pub(super) const NONE: Named = Named { resource: std::ptr::null_mut(), kind: 0, format: 0, width: 0, height: 0, depth: 0, levels: 0, flags: 0, usage: 0, state: 0 };
/// What a texture is at around the call.
pub(super) const WRITTEN: u32 = 1 << 1;
pub(super) const READ: u32 = 1 << 2;

#[repr(C)]
#[derive(Clone, Copy)]
struct Picture {
    header: Header,
    list: *mut c_void,
    /// The picture, depth, movement, exposure, two masks, and where it goes.
    textures: [Named; 7],
    jitter: [f32; 2],
    vectors: [f32; 2],
    render: [u32; 2],
    output: [u32; 2],
    sharpen: u8,
    sharpness: f32,
    milliseconds: f32,
    pre_exposure: f32,
    reset: u8,
    planes: [f32; 2],
    fov: f32,
    meters: f32,
    flags: u32,
}

const _: () = {
    assert!(size_of::<Named>() == 0x30 && size_of::<Create>() == 0x30 && size_of::<Picture>() == 0x1B0);
    assert!(std::mem::offset_of!(Picture, jitter) == 0x168 && std::mem::offset_of!(Picture, sharpness) == 0x18C && std::mem::offset_of!(Picture, reset) == 0x198);
};

/// Where the picture goes, in [`Picture::textures`].
pub(super) const OUT: usize = 6;

/// The library's functions. A context is for one thread at a time.
pub(super) struct Library {
    pub(super) create: unsafe extern "C" fn(*mut *mut c_void, *mut Header, *const c_void) -> u32,
    pub(super) destroy: unsafe extern "C" fn(*mut *mut c_void, *const c_void) -> u32,
    pub(super) query: unsafe extern "C" fn(*mut *mut c_void, *mut Header) -> u32,
    pub(super) dispatch: unsafe extern "C" fn(*mut *mut c_void, *const Header) -> u32,
    /// For frame generation ([`super::fsrfg`]); the upscaler needs none.
    pub(super) configure: Option<unsafe extern "C" fn(*mut *mut c_void, *const Header) -> u32>,
}

static FSR: OnceLock<Library> = OnceLock::new();

/// The library's functions, once it is ready ([`install`]).
pub(super) fn library() -> Option<&'static Library> {
    FSR.get()
}

/// The kind of description that makes a frame generation context.
pub(super) const FRAME_GENERATION: u64 = 0x2_0001;

/// Whether FSR is to be had.
pub(super) fn there() -> bool {
    FSR.get().is_some()
}

/// The effect libraries AMD's loader asks for by name alone.
const EFFECTS: [&str; 2] = [UPSCALER, "amd_fidelityfx_framegeneration_dx12.dll"];

/// Loads the effect libraries that sit beside the loader in `folder` before the loader asks for them (from larp's `ffx.rs`): it asks for them by
/// name alone, and a bare name is looked for beside the program, not beside the loader, so from `fsr\` beside the program it offered no upscaler
/// at all. Windows answers a name alone with the module of that name already loaded, so these copies are the ones the loader gets, and their
/// version is fixed for the run. One of that name loaded before from another folder is left as it is, and said.
fn effects_beside(folder: &Path) {
    use windows_sys::Win32::System::LibraryLoader::{GetModuleFileNameW, GetModuleHandleW, LOAD_WITH_ALTERED_SEARCH_PATH, LoadLibraryExW};
    let wide = |p: &std::ffi::OsStr| -> Vec<u16> { std::os::windows::ffi::OsStrExt::encode_wide(p).chain([0]).collect() };
    let file_of = |module: *mut c_void| {
        let mut name = [0u16; 1024];
        // SAFETY: a loaded module, and a buffer of the length given.
        let n = unsafe { GetModuleFileNameW(module, name.as_mut_ptr(), name.len() as u32) } as usize;
        (n > 0 && n < name.len()).then(|| PathBuf::from(String::from_utf16_lossy(&name[..n])))
    };
    let same = |a: &Path, b: &Path| match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(a), Ok(b)) => a == b,
        _ => a.as_os_str().eq_ignore_ascii_case(b.as_os_str()),
    };
    for name in EFFECTS {
        let path = folder.join(name);
        if !path.is_file() {
            continue;
        }
        // SAFETY: a text with an end; the handle is only read.
        let loaded = unsafe { GetModuleHandleW(wide(std::ffi::OsStr::new(name)).as_ptr()) };
        if !loaded.is_null() {
            match file_of(loaded) {
                Some(earlier) if !same(&earlier, &path) => tracing::warn!("FSR: {} was loaded before, so AMD's loader gets that one and not {}", earlier.display(), path.display()),
                _ => {}
            }
            continue;
        }
        let Ok(path) = std::path::absolute(&path) else { continue };
        // SAFETY: a text with an end. (The libraries it needs are looked for beside it.)
        let module = unsafe { LoadLibraryExW(wide(path.as_os_str()).as_ptr(), std::ptr::null_mut(), LOAD_WITH_ALTERED_SEARCH_PATH) };
        if module.is_null() {
            tracing::warn!("FSR: {} cannot be loaded: {}", path.display(), std::io::Error::last_os_error());
        } else {
            tracing::info!("FSR: {} loaded before AMD's loader asks for it", file_of(module).unwrap_or(path).display());
        }
    }
}

/// Loads the library of `folder` and asks it what it has for this card.
fn prepare(device: &ID3D12Device, folder: &Path) -> Result<String, String> {
    effects_beside(folder);
    // (AMD's denoiser, on an RX 9000 only: `super::rayregen`.)
    super::rayregen::preload(folder);
    let (fsr, path) = loaded(&folder.join(LIBRARY))?;
    let versions = versions(&fsr, device);
    if versions.is_empty() {
        return Err(format!("{} has no upscaler for this card (is {UPSCALER} beside it?)", path.display()));
    }
    let _ = FSR.set(fsr);
    // (Before the first context: the network of FSR 4 that is asked for, `LARP_FSR4_MODEL`; `auto` leaves AMD's choice.)
    super::fsr4_models::apply();
    super::rayregen::probe(device);
    Ok(format!("{}; versions: {}", path.display(), versions.join(", ")))
}

/// A library of FidelityFX's calls at `file`, loaded, and where it is.
fn loaded(file: &Path) -> Result<(Library, PathBuf), String> {
    use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LOAD_WITH_ALTERED_SEARCH_PATH, LoadLibraryExW};
    let path = std::path::absolute(file).map_err(|e| e.to_string())?;
    let shown = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let name: Vec<u16> = std::os::windows::ffi::OsStrExt::encode_wide(path.as_os_str()).chain([0]).collect();
    // SAFETY: a text with an end. (The libraries it needs are looked for beside it.)
    let library = unsafe { LoadLibraryExW(name.as_ptr(), std::ptr::null_mut(), LOAD_WITH_ALTERED_SEARCH_PATH) };
    if library.is_null() {
        return Err(format!("{} cannot be loaded: {}", path.display(), std::io::Error::last_os_error()));
    }
    let export = |name: &CStr| {
        // SAFETY: a library that stays, a text with an end.
        unsafe { GetProcAddress(library, name.as_ptr().cast()) }.map(|f| f as usize).ok_or_else(|| format!("{shown} has no {}", name.to_string_lossy()))
    };
    // SAFETY: the exports by their header.
    let fsr = unsafe {
        Library {
            create: std::mem::transmute::<usize, unsafe extern "C" fn(*mut *mut c_void, *mut Header, *const c_void) -> u32>(export(c"ffxCreateContext")?),
            destroy: std::mem::transmute::<usize, unsafe extern "C" fn(*mut *mut c_void, *const c_void) -> u32>(export(c"ffxDestroyContext")?),
            query: std::mem::transmute::<usize, unsafe extern "C" fn(*mut *mut c_void, *mut Header) -> u32>(export(c"ffxQuery")?),
            dispatch: std::mem::transmute::<usize, unsafe extern "C" fn(*mut *mut c_void, *const Header) -> u32>(export(c"ffxDispatch")?),
            configure: export(c"ffxConfigure").ok().map(|f| std::mem::transmute::<usize, unsafe extern "C" fn(*mut *mut c_void, *const Header) -> u32>(f)),
        }
    };
    Ok((fsr, path))
}

/// DittoSR's library: FidelityFX's calls in one file (`amd_fidelityfx_dx12.dll`, as FSR 3.1's SDK named it), in the folder
/// `LARP_DITTOSR_PATH` names, else `dittosr` beside the program. Loaded at the first question, which is when it is chosen
/// (`upscaler = dittosr`); its own context answers no version question, so none is asked.
static DITTO: OnceLock<Result<Library, String>> = OnceLock::new();

pub(super) fn ditto() -> Option<&'static Library> {
    DITTO
        .get_or_init(|| {
            let folder = std::env::var_os("LARP_DITTOSR_PATH")
                .filter(|p| !p.is_empty())
                .map(PathBuf::from)
                .or_else(|| std::env::current_exe().ok().and_then(|exe| Some(exe.parent()?.join("dittosr"))))
                .ok_or("there is no folder for it")?;
            let file = folder.join("amd_fidelityfx_dx12.dll");
            if !file.is_file() {
                return Err(format!("there is no {}", file.display()));
            }
            let made = loaded(&file).map(|(library, path)| {
                tracing::info!("DittoSR: ready ({})", path.display());
                library
            });
            if let Err(why) = &made {
                tracing::warn!("DittoSR: not to be had, the engine's own upscaler instead: {why}");
                super::upscaler::missing(super::upscaler::Who::Ditto, why);
            }
            made
        })
        .as_ref()
        .ok()
}

/// Whether DittoSR is to be had (loaded at the first question).
pub(super) fn ditto_there() -> bool {
    ditto().is_some()
}

fn text(name: *const i8) -> String {
    if name.is_null() {
        return "?".into();
    }
    // SAFETY: a text with an end, which the library keeps.
    unsafe { CStr::from_ptr(name) }.to_string_lossy().into_owned()
}

/// The upscalers it has for this card, the newest first.
fn versions(fsr: &Library, device: &ID3D12Device) -> Vec<String> {
    offered(fsr, device, CREATE).into_iter().map(|(_, name)| name).collect()
}

/// What it has for this card of the effect a description of `kind` makes, the newest first: each with its number and its name.
pub(super) fn offered(fsr: &Library, device: &ID3D12Device, kind: u64) -> Vec<(u64, String)> {
    let mut count = 0u64;
    let mut ask = Versions { header: alone(VERSIONS), of: kind, device: device.as_raw(), count: &mut count, ids: std::ptr::null_mut(), names: std::ptr::null_mut() };
    // SAFETY: a question without a context, and a place for the number.
    if unsafe { (fsr.query)(std::ptr::null_mut(), &mut ask.header) } != 0 || count == 0 {
        return Vec::new();
    }
    let (mut ids, mut names) = (vec![0u64; count as usize], vec![std::ptr::null(); count as usize]);
    (ask.ids, ask.names) = (ids.as_mut_ptr(), names.as_mut_ptr());
    // SAFETY: room for as many as it said.
    if unsafe { (fsr.query)(std::ptr::null_mut(), &mut ask.header) } != 0 {
        return Vec::new();
    }
    ids.into_iter().zip(names.into_iter().map(text)).collect()
}

/// The version a context of the library's runs, as the library names it.
pub(super) fn provider(fsr: &Library, context: &mut *mut c_void) -> Option<String> {
    let mut provider = Provider { header: alone(PROVIDER), id: 0, name: std::ptr::null() };
    // SAFETY: a context of the library's, and a place for the answer.
    let named = unsafe { (fsr.query)(context, &mut provider.header) } == 0 && !provider.name.is_null();
    named.then(|| text(provider.name))
}

/// Gets FSR ready if there is a folder with it: the one `LARP_FSR_PATH` (larp's name) or `HUSTLER_FSR_PATH` names, or `fsr` beside the program.
pub(super) fn install(device: &ID3D12Device) {
    let named: Option<PathBuf> =
        ["LARP_FSR_PATH", "HUSTLER_FSR_PATH"].into_iter().find_map(|name| std::env::var_os(name).filter(|p| !p.is_empty())).map(PathBuf::from);
    let beside = || std::env::current_exe().ok().and_then(|exe| Some(exe.parent()?.join("fsr")));
    // (A folder somebody names is taken as it is.)
    let own = OWN.load(Relaxed) && named.is_none();
    let Some(mut folder) = named.or_else(beside).filter(|f| f.join(LIBRARY).is_file()) else {
        tracing::info!("FSR: not to be had: there is no {LIBRARY} in the folder fsr beside the program, or in LARP_FSR_PATH / HUSTLER_FSR_PATH");
        super::upscaler::missing(super::upscaler::Who::Fsr, &format!("there is no {LIBRARY} in the folder fsr beside the program"));
        return;
    };
    if own {
        let home = std::env::var_os("LOCALAPPDATA").filter(|p| !p.is_empty()).map(|p| PathBuf::from(p).join(merged_names::HOME));
        match home.ok_or("there is no folder for it".to_owned()).and_then(|home| with_own(&home, &folder)) {
            Ok(made) => {
                tracing::info!("FSR: with the player's own upscaler (FSR 4 INT8 model), in {}", made.display());
                folder = made;
            }
            Err(why) => tracing::warn!("FSR: AMD's own upscaler, not the FSR 4 INT8 model: {why}"),
        }
    }
    match prepare(device, &folder) {
        Ok(what) => {
            tracing::info!("FSR: ready ({what})");
            super::fsrfg::found(device);
        }
        Err(why) => {
            tracing::warn!("FSR: not to be had: {why}");
            super::upscaler::missing(super::upscaler::Who::Fsr, &why);
        }
    }
}

/// What the library has to say.
unsafe extern "C" fn message(kind: u32, text: *const u16) {
    static SAID: AtomicU64 = AtomicU64::new(0);
    if text.is_null() || SAID.fetch_add(1, Relaxed) >= 50 {
        return;
    }
    // SAFETY: a text with an end, there for the call.
    let text = unsafe { String::from_utf16_lossy(windows::core::PCWSTR(text).as_wide()) };
    tracing::warn!("FSR: the library says ({}): {}", if kind == 0 { "an error" } else { "a warning" }, text.trim_end());
}

/// A context of a library's (AMD's, or DittoSR's).
pub(super) struct Context(*mut c_void, &'static Library);

// SAFETY: the library's name for something, used by one thread at a time (whoever holds the engine's contexts).
unsafe impl Send for Context {}

impl Drop for Context {
    /// (Only when the card is through with all it recorded.)
    fn drop(&mut self) {
        // SAFETY: made by the library, and nobody uses it any more.
        unsafe { (self.1.destroy)(&mut self.0, std::ptr::null()) };
    }
}

impl Context {
    /// What the engine describes, made for our device.
    ///
    /// # Safety
    /// `desc` is the engine's description of an upscaler, with its chain.
    pub(super) unsafe fn new(device: &ID3D12Device, desc: *const u8) -> Result<Context, String> {
        let fsr = FSR.get().ok_or("it is not there")?;
        // SAFETY: the caller's.
        unsafe { Context::of(fsr, device, desc) }
    }

    /// The same, by DittoSR's library.
    ///
    /// # Safety
    /// As [`Context::new`].
    pub(super) unsafe fn ditto(device: &ID3D12Device, desc: *const u8) -> Result<Context, String> {
        let ditto = ditto().ok_or("DittoSR is not there")?;
        // SAFETY: the caller's.
        unsafe { Context::of(ditto, device, desc) }
    }

    /// # Safety
    /// As [`Context::new`].
    unsafe fn of(fsr: &'static Library, device: &ID3D12Device, desc: *const u8) -> Result<Context, String> {
        // SAFETY: by contract.
        let engine = unsafe { desc.cast::<Create>().read_unaligned() };
        // (The headers its descriptions are from: in the chain, beside the console's device.)
        let (mut next, mut version) = (engine.header.next, None);
        for _ in 0..8 {
            if next.is_null() {
                break;
            }
            // SAFETY: by contract; the kind says what it is.
            unsafe {
                let header = next.read_unaligned();
                if header.kind == VERSION {
                    version = Some(next.cast::<Version>().read_unaligned().version);
                }
                next = header.next;
            }
        }
        let mut version = version.map(|version| Version { header: alone(VERSION), version });
        let mut backend = Backend { header: alone(BACKEND), device: device.as_raw() };
        if let Some(version) = &mut version {
            backend.header.next = &mut version.header;
        }
        let mut create = Create { header: Header { kind: CREATE, next: &mut backend.header }, message: Some(message), ..engine };
        let mut made = std::ptr::null_mut();
        // SAFETY: a chain of our descriptions, there for the call.
        let said = unsafe { (fsr.create)(&mut made, &mut create.header, std::ptr::null()) };
        if said != 0 || made.is_null() {
            return Err(format!("{:?} to {:?} is refused ({said})", engine.most, engine.output));
        }
        let mut context = Context(made, fsr);
        let mut provider = Provider { header: alone(PROVIDER), id: 0, name: std::ptr::null() };
        // SAFETY: the context just made, and a place for the answer.
        let named = unsafe { (fsr.query)(&mut context.0, &mut provider.header) } == 0;
        tracing::info!("FSR: made for at most {:?} to {:?}, marks {:#x}: {}", engine.most, engine.output, engine.flags, text(if named { provider.name } else { std::ptr::null() }));
        Ok(context)
    }

    /// Whether it is of AMD's library (not DittoSR's).
    pub(super) fn is_amd(&self) -> bool {
        FSR.get().is_some_and(|fsr| std::ptr::eq(fsr, self.1))
    }

    /// The engine's question, if the library answers those.
    ///
    /// # Safety
    /// `desc` is the engine's description of a question, with places for the answers.
    pub(super) unsafe fn query(&mut self, desc: *const u8) -> Option<u32> {
        // SAFETY: by contract.
        let words = match unsafe { desc.cast::<u64>().read_unaligned() } {
            0x1_0004 => 4,
            0x1_0005 => 5,
            0x1_0008 => 3,
            _ => return None,
        };
        let mut copy = [0u64; 5];
        // SAFETY: as long as a question of its kind is.
        unsafe { std::ptr::copy_nonoverlapping(desc, copy.as_mut_ptr().cast(), 8 * words) };
        copy[1] = 0;
        // SAFETY: a context of the library's, a question it knows.
        Some(unsafe { (self.1.query)(&mut self.0, copy.as_mut_ptr().cast()) })
    }

    /// Records a picture. The textures, in the order the description has them, are at [`super::passes::Is::Read`], the last at
    /// [`super::passes::Is::Written`]; they are left so.
    ///
    /// # Safety
    /// `desc` is the engine's description of a picture; `list` is open and ours, and what is named stays until the card is through with it.
    pub(super) unsafe fn record(&mut self, list: &ID3D12GraphicsCommandList7, desc: *const u8, textures: [Option<&ID3D12Resource>; OUT + 1], sharpness: f32) -> Result<(), String> {
        let fsr = self.1;
        // SAFETY: by contract.
        let mut picture = unsafe { desc.cast::<Picture>().read_unaligned() };
        picture.header.next = std::ptr::null_mut();
        picture.list = list.as_raw();
        for (n, (named, texture)) in picture.textures.iter_mut().zip(textures).enumerate() {
            *named = texture.map_or(NONE, |t| describe(t, if n == OUT { WRITTEN } else { READ }));
        }
        (picture.sharpen, picture.sharpness) = (u8::from(sharpness > 0.0), sharpness);
        // SAFETY: by contract.
        match unsafe { (fsr.dispatch)(&mut self.0, &picture.header) } {
            0 => Ok(()),
            said => Err(format!("the library refuses a picture ({said})")),
        }
    }
}

/// The library's number for a format (0: it has none).
pub(super) fn number(format: DXGI_FORMAT) -> u32 {
    match format {
        DXGI_FORMAT_R32G32B32A32_TYPELESS => 1,
        DXGI_FORMAT_R32G32B32A32_UINT => 2,
        DXGI_FORMAT_R32G32B32A32_FLOAT => 3,
        DXGI_FORMAT_R16G16B16A16_FLOAT => 4,
        DXGI_FORMAT_R32G32_FLOAT => 6,
        DXGI_FORMAT_X32_TYPELESS_G8X24_UINT | DXGI_FORMAT_X24_TYPELESS_G8_UINT | DXGI_FORMAT_R8_UINT => 7,
        DXGI_FORMAT_R24G8_TYPELESS | DXGI_FORMAT_D24_UNORM_S8_UINT | DXGI_FORMAT_R24_UNORM_X8_TYPELESS | DXGI_FORMAT_R32_UINT => 8,
        DXGI_FORMAT_R8G8B8A8_TYPELESS => 9,
        DXGI_FORMAT_R8G8B8A8_UNORM => 10,
        DXGI_FORMAT_R8G8B8A8_SNORM => 11,
        DXGI_FORMAT_R8G8B8A8_UNORM_SRGB => 12,
        DXGI_FORMAT_B8G8R8A8_TYPELESS => 13,
        DXGI_FORMAT_B8G8R8A8_UNORM => 14,
        DXGI_FORMAT_B8G8R8A8_UNORM_SRGB => 15,
        DXGI_FORMAT_R11G11B10_FLOAT => 16,
        DXGI_FORMAT_R10G10B10A2_UNORM => 17,
        DXGI_FORMAT_R16G16_FLOAT => 18,
        DXGI_FORMAT_R16G16_UINT => 19,
        DXGI_FORMAT_R16_FLOAT => 21,
        DXGI_FORMAT_R16_UINT => 22,
        DXGI_FORMAT_D16_UNORM | DXGI_FORMAT_R16_UNORM => 23,
        DXGI_FORMAT_R16_SNORM => 24,
        DXGI_FORMAT_R8_UNORM | DXGI_FORMAT_A8_UNORM => 25,
        DXGI_FORMAT_R8G8_UNORM => 26,
        DXGI_FORMAT_R8G8_UINT => 27,
        DXGI_FORMAT_R32G8X24_TYPELESS | DXGI_FORMAT_D32_FLOAT_S8X24_UINT | DXGI_FORMAT_R32_FLOAT_X8X24_TYPELESS | DXGI_FORMAT_D32_FLOAT | DXGI_FORMAT_R32_FLOAT => 28,
        DXGI_FORMAT_R9G9B9E5_SHAREDEXP => 29,
        DXGI_FORMAT_R16G16B16A16_TYPELESS => 30,
        DXGI_FORMAT_R32G32_TYPELESS => 31,
        DXGI_FORMAT_R10G10B10A2_TYPELESS => 32,
        DXGI_FORMAT_R16G16_TYPELESS => 33,
        DXGI_FORMAT_R16_TYPELESS => 34,
        DXGI_FORMAT_R8_TYPELESS => 35,
        DXGI_FORMAT_R8G8_TYPELESS => 36,
        DXGI_FORMAT_R32_TYPELESS => 37,
        DXGI_FORMAT_R8_SNORM => 39,
        _ => 0,
    }
}

/// A texture as the library has it described.
pub(super) fn describe(texture: &ID3D12Resource, state: u32) -> Named {
    // SAFETY: a plain query.
    let desc = unsafe { texture.GetDesc() };
    let depth = match desc.Format {
        DXGI_FORMAT_D16_UNORM | DXGI_FORMAT_D32_FLOAT => 1 << 2,
        DXGI_FORMAT_D24_UNORM_S8_UINT | DXGI_FORMAT_D32_FLOAT_S8X24_UINT => 1 << 2 | 1 << 5,
        _ => 0,
    };
    let kind = match (desc.Dimension, desc.DepthOrArraySize) {
        (D3D12_RESOURCE_DIMENSION_TEXTURE1D, _) => 1,
        (D3D12_RESOURCE_DIMENSION_TEXTURE2D, 6) => 3,
        (D3D12_RESOURCE_DIMENSION_TEXTURE2D, _) => 2,
        (D3D12_RESOURCE_DIMENSION_TEXTURE3D, _) => 4,
        _ => 0,
    };
    Named {
        resource: texture.as_raw(),
        kind,
        format: number(desc.Format),
        width: desc.Width as u32,
        height: desc.Height,
        depth: desc.DepthOrArraySize.into(),
        levels: desc.MipLevels.into(),
        flags: 0,
        usage: depth | if desc.Flags.contains(D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS) { 1 << 1 } else { 0 },
        state,
    }
}

#[cfg(test)]
#[path = "fsr_tests.rs"]
mod tests;
