//! `LARP_FSR4_MODEL` (`auto`, the default, or `fp8`, `int8`, `int8_rdna2`, `lite`): which of FSR 4's networks
//! AMD's upscaler DLL runs. Ported from larp (`crates/larp-gpu/src/fsr4_models.rs`), which has it from PengVIn
//! (`pengvin-hle/src/modules/fidelityfx/models.rs`, GPL-3.0-or-later).
//!
//! The DLL (4.1.2) registers one provider per network under the one version: FP8 for RDNA 4, INT8 for RDNA 3, INT8
//! for RDNA 2 and Lite (INT8) for the RDNA 3.5 and Van Gogh APUs. Making a context runs each provider's support check
//! in that order and takes the first that answers yes. The providers are found by their RTTI class names and the
//! check in each one's vtable is replaced by ours: a chosen network answers yes only for itself (FP8 only where AMD's
//! own check says the card has FP8). `auto` changes nothing (no slot is touched); neither does a DLL without these
//! providers (FSR 4.0.x has one), which keeps its own choice and is said so. Chosen once, before the first context
//! (set before start).

use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Model {
    /// AMD's own choice for the card.
    Auto,
    Fp8,
    Int8,
    /// The INT8 network as built for RDNA 2.
    Int8Rdna2,
    Lite,
}

impl Model {
    fn parse(text: &str) -> Option<Model> {
        Some(match text.trim().to_ascii_lowercase().as_str() {
            "" | "auto" => Model::Auto,
            "fp8" => Model::Fp8,
            "int8" => Model::Int8,
            "int8_rdna2" | "int8-rdna2" => Model::Int8Rdna2,
            "lite" => Model::Lite,
            _ => return None,
        })
    }
}

/// The providers' classes, in the order the DLL tries them.
const PROVIDERS: [(Model, &[u8]); 4] = [
    (Model::Fp8, b".?AVffxProvider_FSR4@@\0"),
    (Model::Int8, b".?AVffxProvider_FSR4_Int8@@\0"),
    (Model::Int8Rdna2, b".?AVffxProvider_FSR4_Int8_Navi2@@\0"),
    (Model::Lite, b".?AVffxProvider_FSR4Lite_Int8@@\0"),
];

/// The support check's slot in each provider's vtable.
const CHECK_SLOT: usize = 2;

static ORIGINAL: [AtomicUsize; 4] = [const { AtomicUsize::new(0) }; 4];
static HOOKED: AtomicBool = AtomicBool::new(false);

/// The network asked for this run (`LARP_FSR4_MODEL`, read once; an unknown word is `auto`, said once).
pub(super) fn chosen() -> Model {
    static CHOSEN: OnceLock<Model> = OnceLock::new();
    *CHOSEN.get_or_init(|| {
        let text = std::env::var("LARP_FSR4_MODEL").unwrap_or_default();
        Model::parse(&text).unwrap_or_else(|| {
            tracing::warn!(value = %text, "FSR 4: LARP_FSR4_MODEL is not auto, fp8, int8, int8_rdna2 or lite: auto");
            Model::Auto
        })
    })
}

/// Whether the provider of `own` answers yes, given the choice and AMD's own answer.
fn answer(chosen: Model, own: Model, amd: impl FnOnce() -> bool) -> bool {
    match chosen {
        Model::Auto => amd(),
        // FP8 needs the card's FP8 matrices: AMD's check says whether it has them.
        Model::Fp8 => own == Model::Fp8 && amd(),
        chosen => own == chosen,
    }
}

type Check = unsafe extern "system" fn(this: usize, desc: usize) -> u8;

fn check(index: usize, this: usize, desc: usize) -> u8 {
    let own = PROVIDERS[index].0;
    let original = ORIGINAL[index].load(Ordering::Acquire);
    // SAFETY: the DLL's own check, read from this slot before it was replaced.
    let amd = || original != 0 && unsafe { std::mem::transmute::<usize, Check>(original)(this, desc) } != 0;
    // Without a device the DLL only lists versions; a DLL hooked only in part keeps its own choice.
    if desc == 0 || !HOOKED.load(Ordering::Acquire) {
        return u8::from(amd());
    }
    u8::from(answer(chosen(), own, amd))
}

unsafe extern "system" fn check_fp8(this: usize, desc: usize) -> u8 {
    check(0, this, desc)
}
unsafe extern "system" fn check_int8(this: usize, desc: usize) -> u8 {
    check(1, this, desc)
}
unsafe extern "system" fn check_int8_rdna2(this: usize, desc: usize) -> u8 {
    check(2, this, desc)
}
unsafe extern "system" fn check_lite(this: usize, desc: usize) -> u8 {
    check(3, this, desc)
}

const CHECKS: [Check; 4] = [check_fp8, check_int8, check_int8_rdna2, check_lite];

/// A section of a mapped image, by RVA.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Section {
    rva: usize,
    size: usize,
}

fn u16_at(image: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(image.get(at..at + 2)?.try_into().ok()?))
}
fn u32_at(image: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(image.get(at..at + 4)?.try_into().ok()?))
}
fn u64_at(image: &[u8], at: usize) -> Option<u64> {
    Some(u64::from_le_bytes(image.get(at..at + 8)?.try_into().ok()?))
}

/// The named section of a mapped PE image's headers.
fn section(image: &[u8], name: &[u8]) -> Option<Section> {
    let nt = u32_at(image, 0x3c)? as usize;
    let count = usize::from(u16_at(image, nt + 6)?);
    let optional = usize::from(u16_at(image, nt + 20)?);
    let table = nt + 24 + optional;
    (0..count).map(|i| table + i * 40).find_map(|at| {
        let raw = image.get(at..at + 8)?;
        let len = raw.iter().position(|&b| b == 0).unwrap_or(8);
        (&raw[..len] == name).then(|| Section {
            size: u32_at(image, at + 8).unwrap_or(0) as usize,
            rva: u32_at(image, at + 12).unwrap_or(0) as usize,
        })
    })
}

/// The RVA of the support check's slot in the vtable of the class named `class` (MSVC x64 RTTI): its type
/// descriptor's name, the complete object locator (signature 1, offset 0, its own RVA last) naming that descriptor in
/// `.rdata`, and the vtable after the locator's address there.
fn check_slot(image: &[u8], base: u64, rdata: Section, class: &[u8]) -> Option<usize> {
    let rdata_end = (rdata.rva + rdata.size).min(image.len());
    let names = image.windows(class.len()).enumerate().filter(|(_, w)| *w == class).map(|(at, _)| at);
    names.filter_map(|name| u32::try_from(name.checked_sub(0x10)?).ok()).find_map(|descriptor| {
        let locator = (rdata.rva..=rdata_end.checked_sub(0x18)?).step_by(4).find(|&at| {
            u32_at(image, at) == Some(1)
                && u32_at(image, at + 4) == Some(0)
                && u32_at(image, at + 0xc) == Some(descriptor)
                && u32_at(image, at + 0x14) == u32::try_from(at).ok()
        })?;
        let pointer = base + locator as u64;
        let meta = (rdata.rva..=rdata_end.checked_sub(8)?).step_by(8).find(|&at| u64_at(image, at) == Some(pointer))?;
        let slot = meta + 8 + CHECK_SLOT * 8;
        (slot + 8 <= rdata_end).then_some(slot)
    })
}

/// The four providers' check slots in `image` (mapped at `base`), each holding code of `.text`.
fn slots(image: &[u8], base: usize) -> Result<[usize; 4], String> {
    let rdata = section(image, b".rdata").ok_or("no .rdata")?;
    let text = section(image, b".text").ok_or("no .text")?;
    let mut slots = [0usize; 4];
    for (i, (model, class)) in PROVIDERS.iter().enumerate() {
        slots[i] =
            check_slot(image, base as u64, rdata, class).ok_or_else(|| format!("no {model:?} provider in the DLL"))?;
        let original = u64_at(image, slots[i]).unwrap_or(0) as usize;
        if !(base + text.rva..base + text.rva + text.size).contains(&original) {
            return Err(format!("the {model:?} provider's check is not code: {original:#x}"));
        }
    }
    Ok(slots)
}

/// Puts our checks in the upscaler DLL the process has loaded, when a network other than `auto` is asked for. Call
/// after the loader listed its versions (the DLL is loaded and its providers made) and before the first context.
pub(super) fn apply() {
    let chosen = chosen();
    if chosen == Model::Auto || HOOKED.load(Ordering::Acquire) {
        return;
    }
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    let name: Vec<u16> = "amd_fidelityfx_upscaler_dx12.dll".encode_utf16().chain([0]).collect();
    // SAFETY: a terminated name; the handle is only read.
    let module = unsafe { GetModuleHandleW(name.as_ptr()) } as usize;
    if module == 0 {
        tracing::warn!(?chosen, "FSR 4: the upscaler DLL is not loaded; LARP_FSR4_MODEL not applied, AMD's choice stays");
        return;
    }
    // SAFETY: the DLL is loaded and its providers were made by its initialisation; no context is made yet.
    match unsafe { hook(module) } {
        Ok(()) => tracing::info!(?chosen, "FSR 4: the network is chosen (LARP_FSR4_MODEL)"),
        Err(e) => tracing::warn!(?chosen, "FSR 4: LARP_FSR4_MODEL not applied ({e}); AMD's choice stays"),
    }
}

/// # Safety
/// `base` is the upscaler DLL's mapped image, whose checks no other thread runs while they are replaced.
unsafe fn hook(base: usize) -> Result<(), String> {
    use windows_sys::Win32::System::Memory::{PAGE_READWRITE, VirtualProtect};
    // SAFETY: the headers of the mapped image.
    let headers = unsafe { std::slice::from_raw_parts(base as *const u8, 0x1000) };
    let size = u32_at(headers, u32_at(headers, 0x3c).ok_or("no PE header")? as usize + 24 + 56).ok_or("no image size")?
        as usize;
    // SAFETY: the whole image is mapped and readable.
    let image = unsafe { std::slice::from_raw_parts(base as *const u8, size) };
    let slots = slots(image, base)?;
    for (i, slot) in slots.into_iter().enumerate() {
        let at = (base + slot) as *mut usize;
        let mut old = 0u32;
        // SAFETY: the vtable slot found above, in the DLL's read-only data: made writable for the one write, then
        // given back its protection.
        unsafe {
            if VirtualProtect(at.cast(), 8, PAGE_READWRITE, &mut old) == 0 {
                return Err(format!("the {:?} provider's check could not be made writable", PROVIDERS[i].0));
            }
            ORIGINAL[i].store(at.read(), Ordering::Release);
            at.write(CHECKS[i] as usize);
            VirtualProtect(at.cast(), 8, old, &mut old);
        }
    }
    HOOKED.store(true, Ordering::Release);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_chosen_network_is_the_only_provider_that_answers_yes() {
        use Model::*;
        // (chosen, AMD's answer for each provider in order, the providers answering yes)
        let cases: [(Model, [bool; 4], [bool; 4]); 7] = [
            (Auto, [true, false, false, false], [true, false, false, false]),
            (Auto, [false, true, false, false], [false, true, false, false]),
            (Fp8, [true, false, false, false], [true, false, false, false]),
            (Fp8, [false, true, false, false], [false, false, false, false]),
            (Int8, [true, false, false, false], [false, true, false, false]),
            (Int8Rdna2, [true, true, false, false], [false, false, true, false]),
            (Lite, [true, false, false, false], [false, false, false, true]),
        ];
        for (chosen, amd, want) in cases {
            let got: Vec<bool> = PROVIDERS.iter().zip(amd).map(|((own, _), amd)| answer(chosen, *own, || amd)).collect();
            assert_eq!(got, want, "{chosen:?} with AMD answering {amd:?}");
        }
        for chosen in [Int8, Int8Rdna2, Lite] {
            for (own, _) in PROVIDERS {
                answer(chosen, own, || panic!("AMD's check asked for {own:?} with {chosen:?} chosen"));
            }
        }
    }

    #[test]
    fn the_words_name_the_networks() {
        assert_eq!(Model::parse(""), Some(Model::Auto));
        assert_eq!(Model::parse(" Auto "), Some(Model::Auto));
        assert_eq!(Model::parse("fp8"), Some(Model::Fp8));
        assert_eq!(Model::parse("INT8"), Some(Model::Int8));
        assert_eq!(Model::parse("int8_rdna2"), Some(Model::Int8Rdna2));
        assert_eq!(Model::parse("lite"), Some(Model::Lite));
        assert_eq!(Model::parse("fast"), None);
    }

    /// A mapped image laid out like MSVC's x64 output: headers, `.rdata` holding a locator and a vtable, `.data`
    /// holding the type descriptor.
    fn image(class: &[u8]) -> (Vec<u8>, u64, usize) {
        let base = 0x1_8000_0000u64;
        let mut image = vec![0u8; 0x4000];
        let nt = 0x80;
        image[0x3c..0x40].copy_from_slice(&(nt as u32).to_le_bytes());
        image[nt + 6..nt + 8].copy_from_slice(&2u16.to_le_bytes());
        image[nt + 20..nt + 22].copy_from_slice(&0xf0u16.to_le_bytes());
        let table = nt + 24 + 0xf0;
        for (i, (name, rva)) in [(&b".rdata"[..], 0x1000u32), (b".data", 0x3000)].into_iter().enumerate() {
            let at = table + i * 40;
            image[at..at + name.len()].copy_from_slice(name);
            image[at + 8..at + 12].copy_from_slice(&0x1000u32.to_le_bytes());
            image[at + 12..at + 16].copy_from_slice(&rva.to_le_bytes());
        }
        // The name once more earlier in the image, with no locator naming it: the search goes on past it.
        image[0x1800..0x1800 + class.len()].copy_from_slice(class);
        let descriptor = 0x3100usize;
        image[descriptor + 0x10..descriptor + 0x10 + class.len()].copy_from_slice(class);
        let locator = 0x1200usize;
        image[locator..locator + 4].copy_from_slice(&1u32.to_le_bytes());
        image[locator + 0xc..locator + 0x10].copy_from_slice(&(descriptor as u32).to_le_bytes());
        image[locator + 0x14..locator + 0x18].copy_from_slice(&(locator as u32).to_le_bytes());
        let meta = 0x1400usize;
        image[meta..meta + 8].copy_from_slice(&(base + locator as u64).to_le_bytes());
        (image, base, meta + 8 + CHECK_SLOT * 8)
    }

    #[test]
    fn the_check_slot_is_found_through_the_class_rtti() {
        let class = PROVIDERS[1].1;
        let (image, base, slot) = image(class);
        let rdata = section(&image, b".rdata").expect(".rdata");
        assert_eq!(rdata, Section { rva: 0x1000, size: 0x1000 });
        assert_eq!(check_slot(&image, base, rdata, class), Some(slot));
        assert_eq!(check_slot(&image, base, rdata, PROVIDERS[3].1), None, "a class the DLL does not hold");
    }

    /// With `LARP_FSR4_DLL` naming an upscaler DLL 4.1.2: its four providers' slots are found, each holding code
    /// (the DLL is loaded as an image, its code not run).
    #[test]
    fn the_shipped_dll_has_the_four_providers() {
        let Some(path) = std::env::var_os("LARP_FSR4_DLL") else {
            eprintln!("LARP_FSR4_DLL not set: skipped");
            return;
        };
        use windows_sys::Win32::System::LibraryLoader::{LOAD_LIBRARY_AS_IMAGE_RESOURCE, LoadLibraryExW};
        use std::os::windows::ffi::OsStrExt;
        let wide: Vec<u16> = path.encode_wide().chain([0]).collect();
        // SAFETY: a terminated path; mapped as an image resource, no code runs.
        let module = unsafe { LoadLibraryExW(wide.as_ptr(), std::ptr::null_mut(), LOAD_LIBRARY_AS_IMAGE_RESOURCE) } as usize;
        assert_ne!(module, 0, "the DLL");
        // The low bits mark a resource mapping; the image starts at the aligned address.
        let base = module & !0xffff;
        // SAFETY: the mapped image's headers and image, as `hook` reads them.
        let headers = unsafe { std::slice::from_raw_parts(base as *const u8, 0x1000) };
        let size = u32_at(headers, u32_at(headers, 0x3c).unwrap() as usize + 24 + 56).unwrap() as usize;
        let image = unsafe { std::slice::from_raw_parts(base as *const u8, size) };
        // Not relocated: the vtables hold the preferred base's addresses.
        let preferred = u64_at(headers, u32_at(headers, 0x3c).unwrap() as usize + 24 + 24).unwrap() as usize;
        let found = slots(image, preferred).expect("the four providers");
        assert!(found.iter().all(|&s| s != 0));
    }
}
