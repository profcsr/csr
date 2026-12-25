//! Reading and writing a few registry values (a user's own under
//! `HKEY_CURRENT_USER`; the machine's only from the elevated helper, see
//! `system::fixes`). Each call names its key and value in full.

#[cfg(windows)]
pub use windows::Win32::System::Registry::{HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};

/// A value as it is stored, and its type.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Value {
    Text(String),
    Texts(Vec<String>),
    Number(u32),
}

/// The 16-bit units of a `REG_MULTI_SZ`: each text ended, then one more end.
pub fn multi_units(texts: &[String]) -> Vec<u16> {
    let mut out: Vec<u16> = Vec::new();
    for t in texts {
        out.extend(t.encode_utf16());
        out.push(0);
    }
    out.push(0);
    out
}

/// The texts of a `REG_MULTI_SZ`'s units (an empty text ends the list).
pub fn multi_texts(units: &[u16]) -> Vec<String> {
    units
        .split(|&u| u == 0)
        .take_while(|s| !s.is_empty())
        .map(String::from_utf16_lossy)
        .collect()
}

#[cfg(windows)]
mod win {
    use super::{HKEY, Value};
    use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
    use windows::Win32::System::Registry::{
        REG_DWORD, REG_MULTI_SZ, REG_SZ, REG_VALUE_TYPE, RRF_RT_REG_DWORD, RRF_RT_REG_MULTI_SZ,
        RRF_RT_REG_SZ, RegGetValueW, RegSetKeyValueW,
    };
    use windows::core::HSTRING;

    /// The value, `Ok(None)` when it (or its key) is not there; another
    /// failure is its Windows error.
    pub fn read(root: HKEY, key: &str, name: &str) -> Result<Option<Value>, u32> {
        let (k, n) = (HSTRING::from(key), HSTRING::from(name));
        let flags = RRF_RT_REG_SZ | RRF_RT_REG_MULTI_SZ | RRF_RT_REG_DWORD;
        for _ in 0..3 {
            let mut size = 0u32;
            let mut kind = REG_VALUE_TYPE(0);
            // SAFETY: a size query without a buffer.
            let status = unsafe {
                RegGetValueW(root, &k, &n, flags, Some(&mut kind), None, Some(&mut size))
            };
            if status == ERROR_FILE_NOT_FOUND {
                return Ok(None);
            }
            if status != ERROR_SUCCESS {
                return Err(status.0);
            }
            let mut buf = vec![0u16; (size as usize).div_ceil(2) + 1];
            let mut len = (buf.len() * 2) as u32;
            // SAFETY: the buffer and its size in bytes go together.
            let status = unsafe {
                RegGetValueW(
                    root,
                    &k,
                    &n,
                    flags,
                    Some(&mut kind),
                    Some(buf.as_mut_ptr().cast()),
                    Some(&mut len),
                )
            };
            if status == windows::Win32::Foundation::ERROR_MORE_DATA {
                continue;
            }
            if status != ERROR_SUCCESS {
                return Err(status.0);
            }
            buf.truncate((len as usize) / 2);
            return Ok(Some(match kind {
                REG_DWORD => Value::Number(u32::from(buf[0]) | (u32::from(buf[1]) << 16)),
                REG_MULTI_SZ => Value::Texts(super::multi_texts(&buf)),
                _ => {
                    let end = buf.iter().position(|&u| u == 0).unwrap_or(buf.len());
                    Value::Text(String::from_utf16_lossy(&buf[..end]))
                }
            }));
        }
        Err(windows::Win32::Foundation::ERROR_MORE_DATA.0)
    }

    /// Writes the value (its key made if needed).
    pub fn write(root: HKEY, key: &str, name: &str, value: &Value) -> Result<(), u32> {
        let (kind, units): (u32, Vec<u16>) = match value {
            Value::Text(t) => (REG_SZ.0, t.encode_utf16().chain([0]).collect()),
            Value::Texts(t) => (REG_MULTI_SZ.0, super::multi_units(t)),
            Value::Number(n) => (REG_DWORD.0, vec![*n as u16, (*n >> 16) as u16]),
        };
        let bytes = (units.len() * 2) as u32;
        // SAFETY: the data and its size in bytes go together; the strings outlive the call.
        let status = unsafe {
            RegSetKeyValueW(
                root,
                &HSTRING::from(key),
                &HSTRING::from(name),
                kind,
                Some(units.as_ptr().cast()),
                bytes,
            )
        };
        if status == ERROR_SUCCESS {
            Ok(())
        } else {
            Err(status.0)
        }
    }
}

#[cfg(windows)]
pub use win::{read, write};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn multi_texts_read_back() {
        let t = vec![
            "?:\\pagefile.sys".to_string(),
            "D:\\pagefile.sys 0 0".to_string(),
        ];
        let units = multi_units(&t);
        assert_eq!(*units.last().unwrap(), 0);
        assert_eq!(multi_texts(&units), t);
        assert!(multi_texts(&[0, 0]).is_empty());
        assert_eq!(multi_units(&[]), vec![0]);
    }
}
