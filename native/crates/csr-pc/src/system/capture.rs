//! The photo mode's and the phone's pictures (csr; larp's `modules/display.rs` `take_screenshot` and `photos.rs`, there from vodka 0.7.7
//! 0baee1c63a "Photo Mode PNG export (#1756)", GPL-3.0-or-later): the title asks the system's capture service for a screenshot when the
//! player takes a photo; upstream's helper had none to give (the game's own service functions answer "not here", `services.rs`), and the
//! photo went nowhere. Here the helper gives the capture object for that service's provider and interface ids (as the title asked for it in
//! larp), and its "take a screenshot" (slot 0x28, `XAppCaptureTakeScreenshot`'s arguments) saves the presented picture as a full-size PNG
//! where F12's screenshots go (`HUSTLER_SCREENSHOT_DIR` / the `screenshot_folder` row), or in `LARP_PHOTO_DIR`.
//!
//! `LARP_PHOTO_EXPORT` (on unless `0`). The picture is taken at the next present, on a thread of its own: the title's thread never waits
//! for it (larp's waited; on this engine the asking thread may be the one that presents). Not tested in play here: the first ask and every
//! saved photo are logged ("photo export: ..."); a title that never asks leaves upstream's line "the game asks for a service there is none
//! of" instead.
use std::ffi::c_void;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::Duration;

use windows::Win32::Foundation::{E_FAIL, E_INVALIDARG, E_NOINTERFACE, S_OK};
use windows::core::HRESULT;

/// The capture service's provider id and the interface id the title asks for (larp's `CAPTURE_PROVIDER`, `CAPTURE_IID_2026`), as their
/// 16 bytes lie in memory.
const PROVIDER: [u8; 16] = guid(0xa4f1_aee2, 0x4bf1, 0x4485, [0xb0, 0x08, 0xa7, 0xc2, 0x6d, 0x52, 0xac, 0x27]);
const INTERFACE: [u8; 16] = guid(0x22e6_72d7, 0xb4e3, 0x406c, [0xbd, 0x50, 0x8f, 0x0d, 0x25, 0x23, 0x6f, 0x9e]);

const fn guid(a: u32, b: u16, c: u16, d: [u8; 8]) -> [u8; 16] {
    let (a, b, c) = (a.to_le_bytes(), b.to_le_bytes(), c.to_le_bytes());
    [a[0], a[1], a[2], a[3], b[0], b[1], c[0], c[1], d[0], d[1], d[2], d[3], d[4], d[5], d[6], d[7]]
}

/// `LARP_PHOTO_EXPORT`: on unless `0`, `off`, `false` or `no`.
fn wanted(value: Option<&str>) -> bool {
    !value.is_some_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "0" | "off" | "false" | "no"))
}

/// F10's `photo_export` row (`settings.ini`): on unless the row says off. `LARP_PHOTO_EXPORT` goes first (the row then shows it, fixed).
static ROW: AtomicBool = AtomicBool::new(true);
/// F10's `photo_location` row: 0 with the screenshots, 1 a `Photos` folder beside the program's folder, 2 Pictures\csr.
static PLACE: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

/// The `photo_export` row (`None`: its default, on), live.
pub(crate) fn set_enabled(on: Option<bool>) {
    ROW.store(on.unwrap_or(true), Relaxed);
}

/// The `photo_location` row by its value's place (0 with the screenshots, 1 Photos, 2 Pictures\csr), live.
pub(crate) fn set_folder(place: u8) {
    PLACE.store(place.min(2), Relaxed);
}

fn on() -> bool {
    match std::env::var("LARP_PHOTO_EXPORT").ok().filter(|v| !v.trim().is_empty()) {
        Some(v) => wanted(Some(&v)),
        None => ROW.load(Relaxed),
    }
}

/// The 16 bytes at `at`, a pointer the title passed, if it looks like one.
fn id_at(at: usize) -> Option<[u8; 16]> {
    // SAFETY: a pointer of the title's to an id in its own data (checked to be above the first 64 KiB, as every mapped address is).
    (at >= 0x1_0000).then(|| unsafe { (at as *const [u8; 16]).read_unaligned() })
}

/// Whether `provider` and `interface` (the ids as they lie in memory) name the capture service.
fn is_capture(provider: Option<[u8; 16]>, interface: Option<[u8; 16]>) -> bool {
    provider == Some(PROVIDER) && interface == Some(INTERFACE)
}

/// The object for the helper's ask of `provider` and `interface` (the title's pointers to their ids), if it is the capture service's and
/// photos are wanted: a pointer to it, as the helper hands objects out.
pub(super) fn answer(provider: usize, interface: usize) -> Option<usize> {
    if !on() || !is_capture(id_at(provider), id_at(interface)) {
        return None;
    }
    static SAID: AtomicBool = AtomicBool::new(false);
    if !SAID.swap(true, Relaxed) {
        tracing::info!("photo export: the title asked for the capture service; its photos are saved as PNG (LARP_PHOTO_EXPORT)");
    }
    Some(&raw const OBJECT as usize)
}

/// An object as the title calls it: a pointer to its methods first.
#[repr(C)]
struct Object {
    methods: &'static Methods,
}

/// The methods, as the title's calls index them.
#[repr(C)]
struct Methods([*const (); 6]);

// SAFETY: nothing in either changes; the methods are plain functions.
unsafe impl Sync for Object {}
// SAFETY: as above.
unsafe impl Sync for Methods {}

static METHODS: Methods = Methods([
    query as *const (),
    kept as *const (),
    kept as *const (),
    nothing as *const (),
    nothing as *const (),
    take as *const (),
]);
static OBJECT: Object = Object { methods: &METHODS };

extern "system" fn query(_: *const Object, _: *const c_void, out: *mut usize) -> HRESULT {
    if !out.is_null() {
        // SAFETY: the caller's room for an answer.
        unsafe { out.write(0) };
    }
    E_NOINTERFACE
}

/// Its count: it is never freed.
extern "system" fn kept(_: *const Object) -> u32 {
    1
}

/// The diagnostic screenshot and clip: not here.
extern "system" fn nothing(_: *const Object) -> HRESULT {
    E_FAIL
}

/// `XAppCaptureTakeScreenshotResult`: the photo's local id, and its formats (1: SDR).
#[repr(C)]
struct Taken {
    local_id: [u8; 250],
    formats: u16,
}
const _: () = assert!(size_of::<Taken>() == 252);

impl Taken {
    fn sdr(id: &str) -> Option<Taken> {
        let mut taken = Taken { local_id: [0; 250], formats: 1 };
        (id.len() < taken.local_id.len()).then(|| {
            taken.local_id[..id.len()].copy_from_slice(id.as_bytes());
            taken
        })
    }
}

/// The folder photos go to: `LARP_PHOTO_DIR`, else the `photo_location` row's.
fn folder() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os("LARP_PHOTO_DIR").filter(|d| !d.is_empty()) {
        return Some(PathBuf::from(dir));
    }
    let program = std::env::current_exe().ok().and_then(|exe| exe.parent().map(PathBuf::from));
    folder_for(PLACE.load(Relaxed), program, std::env::var_os("USERPROFILE").map(PathBuf::from)).or_else(crate::screenshot::folder)
}

/// The folder of choice `place` (larp's `photos.rs`): 1 `Photos` beside the program's folder (its parent's, as larp's beside `bin`), 2 the
/// player's Pictures\csr; 0 (or a folder that cannot be named) where F12's screenshots go (none here: the caller asks for those).
fn folder_for(place: u8, program: Option<PathBuf>, profile: Option<PathBuf>) -> Option<PathBuf> {
    match place {
        1 => program.map(|bin| bin.parent().map_or(bin.clone(), PathBuf::from).join("Photos")),
        2 => profile.map(|home| home.join("Pictures").join("csr")),
        _ => None,
    }
}

/// A photo's id and file name, for a time in milliseconds and this process.
fn local_id(millis: u128) -> String {
    format!("photo-{millis}-{}", std::process::id())
}

extern "system" fn take(_: *const Object, _user: *const c_void, result: *mut Taken) -> HRESULT {
    if result.is_null() {
        return E_INVALIDARG;
    }
    let Some(folder) = folder() else {
        tracing::warn!("photo export: there is no folder for photos");
        return E_FAIL;
    };
    let millis = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_millis();
    let id = local_id(millis);
    let Some(taken) = Taken::sdr(&id) else { return E_FAIL };
    let path = folder.join(format!("{id}.png"));
    let work = move || {
        if let Err(e) = std::fs::create_dir_all(&folder) {
            return tracing::warn!("photo export: {}: {e}", folder.display());
        }
        crate::render::pictures::want(&path);
        let every = Duration::from_millis(20);
        for _ in 0..500 {
            match crate::render::pictures::there(&path) {
                Some(Ok(())) => return tracing::info!("photo export: {}", path.display()),
                Some(Err(why)) => return tracing::warn!("photo export: not saved: {why}"),
                None => std::thread::sleep(every),
            }
        }
        tracing::warn!("photo export: no picture came in 10 s");
    };
    if let Err(e) = std::thread::Builder::new().name("pc-photo".into()).spawn(work) {
        tracing::warn!("photo export: {e}");
        return E_FAIL;
    }
    // SAFETY: the title's room for the answer.
    unsafe { result.write(taken) };
    S_OK
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_capture_services_ids_get_the_object() {
        // {a4f1aee2-4bf1-4485-b008-a7c26d52ac27} as it lies in memory.
        assert_eq!(PROVIDER[..4], [0xe2, 0xae, 0xf1, 0xa4]);
        assert_eq!(PROVIDER[4..8], [0xf1, 0x4b, 0x85, 0x44]);
        assert!(is_capture(Some(PROVIDER), Some(INTERFACE)));
        assert!(!is_capture(Some(INTERFACE), Some(PROVIDER)));
        assert!(!is_capture(None, Some(INTERFACE)));
        assert_eq!(id_at(0x10), None);
        let id = INTERFACE;
        assert_eq!(id_at(&raw const id as usize), Some(INTERFACE));
    }

    #[test]
    fn the_photo_folder_row_names_its_folders() {
        let (bin, home) = (PathBuf::from(r"C:\csr\bin"), PathBuf::from(r"C:\Users\me"));
        assert_eq!(folder_for(1, Some(bin.clone()), Some(home.clone())), Some(PathBuf::from(r"C:\csr\Photos")));
        assert_eq!(folder_for(2, Some(bin.clone()), Some(home)), Some(PathBuf::from(r"C:\Users\me\Pictures\csr")));
        // With the screenshots: the caller asks where those go.
        assert_eq!(folder_for(0, Some(bin), None), None);
        assert_eq!(folder_for(2, None, None), None);
    }

    #[test]
    fn a_photo_is_wanted_unless_switched_off_and_its_id_fits() {
        assert!(wanted(None) && wanted(Some("1")) && !wanted(Some(" OFF ")) && !wanted(Some("0")));
        let taken = Taken::sdr(&local_id(1_766_000_000_000)).unwrap();
        assert!(taken.local_id.starts_with(b"photo-1766000000000-") && taken.formats == 1);
        assert!(Taken::sdr(&"x".repeat(250)).is_none());
        assert_eq!(METHODS.0[5], take as *const ());
    }
}
