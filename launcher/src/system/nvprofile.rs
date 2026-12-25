//! NVIDIA's shader heap for the program: a setting of NVIDIA's driver
//! profile for `csr.exe` (setting `0x001ABC0F`, bytes; 512 MiB when none is
//! set). The program has been seen to lose its device with that little, and
//! asks for 1 GiB at every start; only an administrator may write it. Read
//! here without rights; written only by the elevated run of the fix (see
//! `system::fixes`). The setting stays in the driver's profile when csr is
//! gone (NVIDIA Profile Inspector shows and removes it).
//!
//! NVAPI's driver settings calls, by their numbers (`nvapi_interface.h`),
//! as the program's own `render/driver_profile.rs` makes them.

use std::path::Path;

/// The setting.
pub const SETTING: u32 = 0x001A_BC0F;
/// What the program asks for.
pub const ENOUGH: u32 = 1 << 30;
/// What the driver has without the setting.
pub const DRIVER_DEFAULT: u32 = 512 << 20;
/// The profile a program without one is put into.
const PROFILE: &str = "csr";

/// What the driver's profile says for the program.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Heap {
    /// The heap in bytes (`None`: not set, the driver's default).
    Set(Option<u32>),
    /// No NVIDIA driver settings here, or a call refused: why.
    Unread(String),
}

impl Heap {
    /// The bytes the program gets.
    pub fn bytes(&self) -> Option<u32> {
        match self {
            Heap::Set(b) => Some(b.unwrap_or(DRIVER_DEFAULT)),
            Heap::Unread(_) => None,
        }
    }
}

/// Reads the setting for `program` (no rights needed).
pub fn read(program: &Path) -> Heap {
    #[cfg(windows)]
    match win::session(program, None) {
        Ok((before, _)) => Heap::Set(before),
        Err(why) => Heap::Unread(why),
    }
    #[cfg(not(windows))]
    {
        let _ = program;
        Heap::Unread("Windows only".into())
    }
}

/// Writes at least [`ENOUGH`] for `program` (administrator only): the
/// value before, and now.
pub fn write(program: &Path) -> Result<(Option<u32>, u32), String> {
    #[cfg(windows)]
    {
        win::session(program, Some(ENOUGH)).map(|(b, n)| (b, n.unwrap_or(ENOUGH)))
    }
    #[cfg(not(windows))]
    {
        let _ = program;
        Err("Windows only".into())
    }
}

#[cfg(windows)]
mod win {
    use std::ffi::c_void;
    use std::path::Path;

    use windows::Win32::System::LibraryLoader::{
        GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
    };
    use windows::core::{s, w};

    use super::{PROFILE, SETTING};

    const NO_SUCH_SETTING: i32 = -160;
    const NO_SUCH_PROFILE: i32 = -163;
    const NO_SUCH_PROGRAM: i32 = -166;
    const ADMINISTRATORS_ONLY: i32 = -137;

    type Text = [u16; 2048];
    type Handle = *mut c_void;

    #[repr(C)]
    struct Profile {
        version: u32,
        name: Text,
        cards: u32,
        predefined: u32,
        programs: u32,
        settings: u32,
    }

    #[repr(C)]
    struct Program {
        version: u32,
        predefined: u32,
        name: Text,
        friendly: Text,
        launcher: Text,
    }

    /// `NVDRS_SETTING_V1`: its values are a number, a text or bytes,
    /// whichever is longest; a number is the first four bytes.
    #[repr(C)]
    struct Setting {
        version: u32,
        name: Text,
        id: u32,
        kind: u32,
        place: u32,
        predefined_now: u32,
        predefined_valid: u32,
        predefined: [u32; 1025],
        value: [u32; 1025],
    }

    const _: () = assert!(
        size_of::<Profile>() == 4116
            && size_of::<Program>() == 12296
            && size_of::<Setting>() == 12320
    );

    /// A structure of the driver's, zeroed, with its version (its size and 1).
    fn empty<T>() -> Box<T> {
        // SAFETY: only the three above are made: integers throughout, each
        // beginning with its version.
        unsafe {
            let mut new: Box<T> = Box::new(std::mem::zeroed());
            (&raw mut *new)
                .cast::<u32>()
                .write(size_of::<T>() as u32 | 1 << 16);
            new
        }
    }

    pub(super) fn text(from: &str) -> Option<Text> {
        let mut to = [0u16; 2048];
        let units: Vec<u16> = from.encode_utf16().collect();
        if units.len() >= to.len() {
            return None;
        }
        to[..units.len()].copy_from_slice(&units);
        Some(to)
    }

    fn good(answer: i32, what: &str) -> Result<(), String> {
        match answer {
            0 => Ok(()),
            ADMINISTRATORS_ONLY => Err(format!("{what}: administrators only ({answer})")),
            _ => Err(format!("{what}: {answer}")),
        }
    }

    type Query = unsafe extern "C" fn(u32) -> *const c_void;

    /// NVAPI, from Windows' folder, started.
    fn driver() -> Result<Query, String> {
        // SAFETY: the driver's library from Windows' folder (kept loaded);
        // its one export has this signature.
        unsafe {
            let lib = LoadLibraryExW(w!("nvapi64.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32)
                .map_err(|_| "no NVIDIA driver here (nvapi64.dll)".to_string())?;
            let f = GetProcAddress(lib, s!("nvapi_QueryInterface"))
                .ok_or("nvapi64.dll has no nvapi_QueryInterface")?;
            let query: Query =
                std::mem::transmute::<unsafe extern "system" fn() -> isize, Query>(f);
            let init: unsafe extern "C" fn() -> i32 = get(query, 0x0150_E828)?;
            good(init(), "NvAPI_Initialize")?;
            Ok(query)
        }
    }

    /// Function `id`.
    ///
    /// # Safety
    /// `F` is that function's pointer type.
    unsafe fn get<F: Copy>(query: Query, id: u32) -> Result<F, String> {
        const { assert!(size_of::<F>() == size_of::<*const c_void>()) };
        // SAFETY: NVAPI's own question for its functions; the caller's word for the type.
        unsafe {
            let at = query(id);
            if at.is_null() {
                Err(format!("NVIDIA's driver has no function {id:#010x}"))
            } else {
                Ok(std::mem::transmute_copy(&at))
            }
        }
    }

    /// Reads the setting of `program`'s profile; with `want`, writes at
    /// least that much (the profile made and the program put into it if
    /// there is none) and saves. The value before (`None`: not set), and
    /// after.
    pub(super) fn session(
        program: &Path,
        want: Option<u32>,
    ) -> Result<(Option<u32>, Option<u32>), String> {
        let mut whole = program
            .to_str()
            .and_then(text)
            .ok_or("the program's path does not fit")?;
        let name = program
            .file_name()
            .and_then(|n| n.to_str())
            .and_then(text)
            .ok_or("the program's name does not fit")?;
        let query = driver()?;
        // SAFETY: NVAPI's functions with their header's signatures; every
        // pointer is to a value of ours that lives through the call.
        unsafe {
            let open: unsafe extern "C" fn(*mut Handle) -> i32 = get(query, 0x0694_D52E)?;
            let close: unsafe extern "C" fn(Handle) -> i32 = get(query, 0xDAD9_CFF8)?;
            let load: unsafe extern "C" fn(Handle) -> i32 = get(query, 0x375D_BD6B)?;
            let save: unsafe extern "C" fn(Handle) -> i32 = get(query, 0xFCBC_7E14)?;
            let find: unsafe extern "C" fn(Handle, *mut u16, *mut Handle, *mut Program) -> i32 =
                get(query, 0xEEE5_66B2)?;
            let by_name: unsafe extern "C" fn(Handle, *mut u16, *mut Handle) -> i32 =
                get(query, 0x7E4A_9A0B)?;
            let new_profile: unsafe extern "C" fn(Handle, *mut Profile, *mut Handle) -> i32 =
                get(query, 0xCC17_6068)?;
            let new_program: unsafe extern "C" fn(Handle, Handle, *mut Program) -> i32 =
                get(query, 0x4347_A9DE)?;
            let read: unsafe extern "C" fn(Handle, Handle, u32, *mut Setting) -> i32 =
                get(query, 0x73BF_8338)?;
            let write: unsafe extern "C" fn(Handle, Handle, *mut Setting) -> i32 =
                get(query, 0x577D_D202)?;
            let mut all: Handle = std::ptr::null_mut();
            good(open(&mut all), "NvAPI_DRS_CreateSession")?;
            let done = (|| {
                good(load(all), "NvAPI_DRS_LoadSettings")?;
                let mut profile: Handle = std::ptr::null_mut();
                let found = find(
                    all,
                    whole.as_mut_ptr(),
                    &mut profile,
                    &mut *empty::<Program>(),
                );
                if found == NO_SUCH_PROGRAM && want.is_none() {
                    return Ok((None, None));
                }
                let new = found == NO_SUCH_PROGRAM;
                if new {
                    let mut ours = text(PROFILE).ok_or("a name")?;
                    let there = by_name(all, ours.as_mut_ptr(), &mut profile);
                    if there == NO_SUCH_PROFILE {
                        let mut made = empty::<Profile>();
                        made.name = ours;
                        good(
                            new_profile(all, &mut *made, &mut profile),
                            "NvAPI_DRS_CreateProfile",
                        )?;
                    } else {
                        good(there, "NvAPI_DRS_FindProfileByName")?;
                    }
                    let mut p = empty::<Program>();
                    p.name = name;
                    good(
                        new_program(all, profile, &mut *p),
                        "NvAPI_DRS_CreateApplication",
                    )?;
                } else {
                    good(found, "NvAPI_DRS_FindApplicationByName")?;
                }
                let mut setting = empty::<Setting>();
                let before = match read(all, profile, SETTING, &mut *setting) {
                    NO_SUCH_SETTING => None,
                    answer => {
                        good(answer, "NvAPI_DRS_GetSetting")?;
                        Some(setting.value[0])
                    }
                };
                let Some(want) = want else {
                    return Ok((before, before));
                };
                let now = before.unwrap_or(0).max(want);
                if Some(now) != before {
                    let mut s = empty::<Setting>();
                    (s.id, s.value[0]) = (SETTING, now);
                    good(write(all, profile, &mut *s), "NvAPI_DRS_SetSetting")?;
                }
                if new || Some(now) != before {
                    good(save(all), "NvAPI_DRS_SaveSettings")?;
                }
                Ok((before, Some(now)))
            })();
            close(all);
            done
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn the_drivers_structures_say_their_size() {
            assert_eq!(
                (
                    empty::<Profile>().version,
                    empty::<Program>().version,
                    empty::<Setting>().version
                ),
                (0x1_1014, 0x1_3008, 0x1_3020)
            );
            assert_eq!(text("ab").unwrap()[..3], [97, 98, 0]);
            assert!(text(&"x".repeat(2048)).is_none());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_heap_not_set_is_the_drivers_default() {
        assert_eq!(Heap::Set(None).bytes(), Some(DRIVER_DEFAULT));
        assert_eq!(Heap::Set(Some(ENOUGH)).bytes(), Some(ENOUGH));
        assert_eq!(Heap::Unread("x".into()).bytes(), None);
    }
}
