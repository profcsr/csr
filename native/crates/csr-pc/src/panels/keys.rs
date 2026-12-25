//! csr: the keys that open the menu and step the figures, if the player wants others (`LARP_MENU_KEYS`, `LARP_OVERLAY_KEY`).
//!
//! `LARP_MENU_KEYS` names two keys, the menu's (F1: the engine's look) and the classic panel's (F10), as `F1,F10`; one name alone moves
//! only the menu's. `LARP_OVERLAY_KEY` names the figures' key (F9). A name is a function key that nothing else of ours takes: F1, F2, F3,
//! F9, F10 or F11 (F2 and F3 only with csr's overlay, `CSR_OVERLAY` on: without it they are the engine's panels; Alt+F4 closes the window,
//! F5, F6 and F8 are the keyboard's modes, F7 the first-person view, F12 the screenshot). Two keys the same, or a name that is not one of
//! those, is said once in the log, and the keys stay as they were. Unset: F1, F10 and F9, as without it.
//!
//! Lineage: vodka v0.9.0/v0.9.1 (#4204, #4440 by James-bb-ALT: the menu on another key, the overlay key with a conflict check),
//! GPL-3.0-or-later; written anew for csr's panels.

use std::sync::OnceLock;

const F1: u8 = 0x70;
const F9: u8 = 0x78;
const F10: u8 = 0x79;

/// The keys a player may give them; the engine's panels' two only with csr's overlay.
const FREE: [u8; 4] = [0x70, 0x78, 0x79, 0x7A];
const PANELS: [u8; 2] = [0x71, 0x72];

/// The menu's key, the classic panel's and the figures'.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Keys {
    pub(crate) menu: u8,
    pub(crate) classic: u8,
    pub(crate) figures: u8,
}

const AS_THEY_ARE: Keys = Keys { menu: F1, classic: F10, figures: F9 };

/// A function key's name (`F2`, any case) as one of [`FREE`] (or of [`PANELS`], with `overlay`: csr's overlay is on).
fn key(name: &str, overlay: bool) -> Result<u8, String> {
    let name = name.trim();
    let n = name.get(1..).filter(|_| name.starts_with(['F', 'f'])).and_then(|n| n.parse::<u8>().ok()).filter(|n| (1..=12).contains(n));
    let free = |vk: &u8| FREE.contains(vk) || overlay && PANELS.contains(vk);
    n.map(|n| 0x6F + n).filter(free).ok_or_else(|| format!("{name:?} is not one of F1, F2, F3, F9, F10, F11 (F2 and F3 with csr's overlay)"))
}

/// The keys the two switches' values give (`overlay`: csr's overlay is on); why not, where they give none.
fn of(menu: Option<&str>, overlay_key: Option<&str>, overlay: bool) -> Result<Keys, String> {
    let key = |name: &str| key(name, overlay);
    let mut keys = AS_THEY_ARE;
    if let Some(menu) = menu.map(str::trim).filter(|m| !m.is_empty()) {
        let mut names = menu.split(',');
        keys.menu = key(names.next().unwrap_or_default())?;
        if let Some(classic) = names.next() {
            keys.classic = key(classic)?;
        }
        if names.next().is_some() {
            return Err(format!("LARP_MENU_KEYS names two keys at the most, not {menu:?}"));
        }
    }
    if let Some(figures) = overlay_key.map(str::trim).filter(|o| !o.is_empty()) {
        keys.figures = key(figures)?;
    }
    if keys.menu == keys.classic || keys.menu == keys.figures || keys.classic == keys.figures {
        return Err("two of them are the same key".to_owned());
    }
    Ok(keys)
}

/// The keys, read once.
pub(crate) fn keys() -> Keys {
    static KEYS: OnceLock<Keys> = OnceLock::new();
    *KEYS.get_or_init(|| {
        let (menu, overlay) = (std::env::var("LARP_MENU_KEYS").ok(), std::env::var("LARP_OVERLAY_KEY").ok());
        match of(menu.as_deref(), overlay.as_deref(), super::csr::on()) {
            Ok(keys) => {
                if keys != AS_THEY_ARE {
                    let name = |vk: u8| format!("F{}", vk - 0x6F);
                    tracing::info!("keys: the menu on {}, the classic panel on {}, the figures on {}", name(keys.menu), name(keys.classic), name(keys.figures));
                }
                keys
            }
            Err(why) => {
                tracing::warn!("keys: LARP_MENU_KEYS / LARP_OVERLAY_KEY: {why}; F1, F10 and F9 stay");
                AS_THEY_ARE
            }
        }
    })
}

/// Whether a key opens the menu or the classic panel.
pub(crate) fn is_menu(vk: usize) -> bool {
    let k = keys();
    vk == usize::from(k.menu) || vk == usize::from(k.classic)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unset_the_keys_are_as_they_were() {
        assert_eq!(of(None, None, true), Ok(AS_THEY_ARE));
        assert_eq!(of(Some(" "), Some(""), false), Ok(AS_THEY_ARE));
    }

    #[test]
    fn the_menu_and_the_figures_go_to_free_function_keys() {
        assert_eq!(of(Some("F11"), None, false), Ok(Keys { menu: 0x7A, ..AS_THEY_ARE }));
        assert_eq!(of(Some("f2, F11"), Some("F3"), true), Ok(Keys { menu: 0x71, classic: 0x7A, figures: 0x72 }));
        assert_eq!(of(Some("F10,F1"), None, false), Ok(Keys { menu: F10, classic: F1, figures: F9 }));
    }

    #[test]
    fn taken_keys_doubles_and_nonsense_keep_them_as_they_were() {
        let taken = [(Some("F4"), None), (Some("F5"), None), (Some("F7"), None), (None, Some("F12")), (Some("F9"), None), (Some("F11,F11"), None), (Some("Q"), None), (Some("F1,F10,F11"), None), (None, Some("F13"))];
        for (menu, figures) in taken {
            assert!(of(menu, figures, true).is_err(), "{menu:?} {figures:?}");
        }
        // The engine's panels' keys without csr's overlay.
        assert!(of(Some("F2"), None, false).is_err() && of(None, Some("F3"), false).is_err());
    }
}
