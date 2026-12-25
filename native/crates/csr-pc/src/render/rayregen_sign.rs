//! Who signed a library, by its Authenticode signature: FSR Ray Regeneration ([`super::rayregen`]) loads AMD's denoiser
//! (`amd_fidelityfx_denoiser_dx12.dll`) and asks AMD's loader for it only when both files carry a valid signature whose signer is Advanced
//! Micro Devices. A file that is not AMD's is neither loaded nor asked for.
//!
//! The chain is checked by Windows (`WinVerifyTrust`, `WINTRUST_ACTION_GENERIC_VERIFY_V2`, revocation not fetched: no network); the signer is
//! the simple name of the first signer's leaf certificate (`CertGetNameStringW`, `CERT_NAME_SIMPLE_DISPLAY_TYPE`). From larp picks110
//! 9c0acbbe0a (`rayregen/sign.rs`, ours, GPL-3.0-or-later).
use std::path::Path;

/// The signer's name AMD's libraries carry.
pub(super) const AMD: &str = "Advanced Micro Devices";

/// Whether a certificate's simple name is AMD's (`Advanced Micro Devices`, `Advanced Micro Devices, Inc.`).
pub(super) fn is_amd(signer: &str) -> bool {
    signer.trim().starts_with(AMD)
}

// The two helpers that read a verification's state (`wintrust.h`), declared here: windows-sys keeps them behind two more features of its
// own, and nothing else of those is needed.
#[link(name = "wintrust")]
unsafe extern "system" {
    fn WTHelperProvDataFromStateData(state: windows_sys::Win32::Foundation::HANDLE) -> *mut std::ffi::c_void;
    fn WTHelperGetProvSignerFromChain(
        provider: *mut std::ffi::c_void,
        signer: u32,
        counter_signer: i32,
        counter_signer_index: u32,
    ) -> *mut windows_sys::Win32::Security::WinTrust::CRYPT_PROVIDER_SGNR;
}

/// The signer of `path` when its Authenticode signature is valid: Ok with the leaf certificate's simple name, Err with why not.
pub(super) fn signer(path: &Path) -> Result<String, String> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Security::Cryptography::{CERT_NAME_SIMPLE_DISPLAY_TYPE, CertGetNameStringW};
    use windows_sys::Win32::Security::WinTrust::*;
    let file: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    let mut info = WINTRUST_FILE_INFO {
        cbStruct: size_of::<WINTRUST_FILE_INFO>() as u32,
        pcwszFilePath: file.as_ptr(),
        hFile: std::ptr::null_mut(),
        pgKnownSubject: std::ptr::null_mut(),
    };
    let mut data = WINTRUST_DATA {
        cbStruct: size_of::<WINTRUST_DATA>() as u32,
        dwUIChoice: WTD_UI_NONE,
        fdwRevocationChecks: WTD_REVOKE_NONE,
        dwUnionChoice: WTD_CHOICE_FILE,
        Anonymous: WINTRUST_DATA_0 { pFile: &mut info },
        dwStateAction: WTD_STATEACTION_VERIFY,
        dwProvFlags: WTD_CACHE_ONLY_URL_RETRIEVAL | WTD_REVOCATION_CHECK_NONE,
        ..Default::default()
    };
    let mut action = WINTRUST_ACTION_GENERIC_VERIFY_V2;
    // SAFETY: filled descriptions that live through every call below.
    let code = unsafe { WinVerifyTrust(std::ptr::null_mut(), &mut action, (&raw mut data).cast()) };
    let name = if code == 0 {
        // SAFETY: the state the verification above opened, read before it is closed; each pointer checked before it is followed.
        unsafe {
            let provider = WTHelperProvDataFromStateData(data.hWVTStateData);
            let signer = if provider.is_null() { std::ptr::null_mut() } else { WTHelperGetProvSignerFromChain(provider, 0, 0, 0) };
            let cert = if signer.is_null() || (*signer).csCertChain == 0 || (*signer).pasCertChain.is_null() { std::ptr::null() } else { (*(*signer).pasCertChain).pCert };
            if cert.is_null() {
                Err(format!("{}: the signature names no signer", path.display()))
            } else {
                let mut text = [0u16; 256];
                let length = CertGetNameStringW(cert, CERT_NAME_SIMPLE_DISPLAY_TYPE, 0, std::ptr::null(), text.as_mut_ptr(), text.len() as u32) as usize;
                // (The length counts the end.)
                Ok(String::from_utf16_lossy(&text[..length.saturating_sub(1).min(text.len())]))
            }
        }
    } else {
        Err(format!("{} has no valid Authenticode signature ({:#x})", path.display(), code as u32))
    };
    data.dwStateAction = WTD_STATEACTION_CLOSE;
    // SAFETY: as above; gives back what the first call opened.
    unsafe { WinVerifyTrust(std::ptr::null_mut(), &mut action, (&raw mut data).cast()) };
    name
}

/// Ok with the signer when `path` is validly signed by AMD; Err with why not.
pub(super) fn amd(path: &Path) -> Result<String, String> {
    let signer = signer(path)?;
    if is_amd(&signer) { Ok(signer) } else { Err(format!("{} is signed by {signer:?}, not by {AMD}", path.display())) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_amds_name_is_amds() {
        assert!(is_amd("Advanced Micro Devices, Inc."));
        assert!(is_amd(" Advanced Micro Devices"));
        assert!(!is_amd("NVIDIA Corporation"));
        assert!(!is_amd("Not Advanced Micro Devices"));
        assert!(!is_amd(""));
    }

    #[test]
    fn an_unsigned_file_is_refused_and_a_system_library_is_no_amd_one() {
        let folder = std::env::temp_dir().join(format!("csr-rayregen-sign-{}", std::process::id()));
        std::fs::create_dir_all(&folder).expect("the folder");
        let path = folder.join("amd_fidelityfx_denoiser_dx12.dll");
        std::fs::write(&path, b"not a library").expect("a file");
        let unsigned = amd(&path);
        std::fs::remove_dir_all(&folder).expect("the folder goes");
        assert!(unsigned.is_err());
        // (Catalog-signed system files carry no signature of their own: either answer will do, but no crash, and no AMD name.)
        let system = std::env::var_os("SystemRoot").map_or_else(|| std::path::PathBuf::from(r"C:\Windows"), std::path::PathBuf::from);
        if let Ok(name) = signer(&system.join("explorer.exe")) {
            assert!(!is_amd(&name), "{name}");
        }
    }
}
