//! A small macro for the settings' fixed choices: each variant has the
//! value stored in `csr.ini` and an i18n key for its label.

/// Common behaviour of every choice enum.
pub trait Choice: Copy + PartialEq + 'static {
    const ALL: &'static [Self];
    /// The value written to `csr.ini`.
    fn key(self) -> &'static str;
    /// The i18n key of the label shown in the UI.
    fn label_key(self) -> &'static str;

    fn from_key(s: &str) -> Option<Self> {
        let s = s.trim();
        Self::ALL
            .iter()
            .copied()
            .find(|c| c.key().eq_ignore_ascii_case(s))
    }
}

macro_rules! choice {
    ($(#[$meta:meta])* $name:ident { $($variant:ident => $key:literal, $label:literal;)+ }) => {
        $(#[$meta])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum $name { $($variant),+ }

        impl $crate::config::choice::Choice for $name {
            const ALL: &'static [Self] = &[$(Self::$variant),+];
            fn key(self) -> &'static str {
                match self { $(Self::$variant => $key),+ }
            }
            fn label_key(self) -> &'static str {
                match self { $(Self::$variant => $label),+ }
            }
        }
    };
}

pub(crate) use choice;
