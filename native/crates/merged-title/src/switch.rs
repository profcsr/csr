//! The switch words, as `csr_core::switch` reads them, and the two readings larp's patches use that upstream lacks.
pub use csr_core::switch::{on, word};

use std::ffi::OsStr;

/// The switch `name`: `Some(true)` for an on word, `Some(false)` for an off word, `None` unset, empty, or another word (its default kept,
/// with a warning). As larp's `larp_core::switch::asked`.
pub fn asked(name: &str) -> Option<bool> {
    asked_in(name, std::env::var_os(name).as_deref())
}

fn asked_in(name: &str, value: Option<&OsStr>) -> Option<bool> {
    let text = value?.to_string_lossy().trim().to_ascii_lowercase();
    match text.as_str() {
        "" => None,
        "1" | "on" | "true" | "yes" => Some(true),
        "0" | "off" | "false" | "no" => Some(false),
        _ => {
            tracing::warn!("{name}: {text:?} is not a switch word, its default is kept; use 1 or 0");
            None
        }
    }
}

/// A value already read, as [`on`] reads one: unset and the off words off, the on words on, anything else on with a warning.
pub fn value_on(name: &str, value: Option<&OsStr>) -> bool {
    match value.map(|v| v.to_string_lossy().trim().to_ascii_lowercase()).as_deref() {
        None | Some("" | "0" | "off" | "false" | "no") => false,
        Some("1" | "on" | "true" | "yes") => true,
        Some(other) => {
            tracing::warn!("{name}: {other:?} is not a switch word, read as on; use 1 or 0");
            true
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{asked_in, value_on};
    use std::ffi::OsStr;

    #[test]
    fn asked_tells_unset_from_off() {
        let a = |v: &str| asked_in("X", Some(OsStr::new(v)));
        assert_eq!(asked_in("X", None), None);
        assert_eq!(a(" "), None);
        assert_eq!(a("0 "), Some(false));
        assert_eq!(a("ON"), Some(true));
        assert_eq!(a("maybe"), None);
    }

    #[test]
    fn value_on_reads_as_on_does() {
        assert!(!value_on("X", None));
        assert!(!value_on("X", Some(OsStr::new("off"))));
        assert!(value_on("X", Some(OsStr::new("1"))));
        assert!(value_on("X", Some(OsStr::new("what"))));
    }
}
