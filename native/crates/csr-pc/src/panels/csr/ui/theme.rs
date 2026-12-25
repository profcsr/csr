//! The overlay's colours and measures: dark and calm, one accent. Surfaces step up in small
//! lightness steps (page, panel, raised, hover, pressed) and hairlines of white at low alpha
//! part them; shadows only under what floats (the menu, toasts). The accent marks the one
//! thing to act on and what is selected, never data; status colours only say status.
//! Every readable text level keeps a contrast of at least 4.5:1 on the surfaces it is drawn
//! on (the tests check it). Measures are at 1080 lines and 96 DPI, on a 4/8 scale.

pub type Rgb = [u8; 3];

/// The page under everything (the menu's dimmed backdrop).
pub const BG: Rgb = [0x0d, 0x0e, 0x12];
/// A panel.
pub const PANEL: Rgb = [0x16, 0x18, 0x1e];
/// A well in a panel (graphs, the help pane).
pub const INSET: Rgb = [0x11, 0x13, 0x18];
/// A control raised from the panel (keys, segments not picked, tracks).
pub const RAISED: Rgb = [0x1f, 0x22, 0x2a];
/// A raised control the cursor is near.
pub const HOVER: Rgb = [0x29, 0x2d, 0x37];
/// A raised control held.
pub const PRESSED: Rgb = [0x33, 0x38, 0x45];
/// Hairlines: white at these alphas.
pub const LINE: f32 = 0.08;
pub const LINE_STRONG: f32 = 0.16;

/// Text: primary, secondary, tertiary (not on [`HOVER`]) and disabled.
pub const TEXT: Rgb = [0xee, 0xf0, 0xf5];
pub const TEXT2: Rgb = [0xa7, 0xad, 0xbb];
pub const TEXT3: Rgb = [0x8a, 0x90, 0xa0];
pub const DISABLED: Rgb = [0x5a, 0x5f, 0x6c];

/// The accent ("signal": a warm pink-red), and the ink on it.
pub const ACCENT: Rgb = [0xff, 0x5f, 0x7e];
pub const ON_ACCENT: Rgb = [0x1a, 0x0a, 0x0f];
/// What of the accent is laid over a panel for a soft selected ground.
pub const ACCENT_SOFT: f32 = 0.18;

/// Status: done or at once, to watch or at the next start, wrong.
pub const SUCCESS: Rgb = [0x45, 0xc4, 0x8b];
pub const WARNING: Rgb = [0xf0, 0xb4, 0x4c];
pub const DANGER: Rgb = [0xff, 0x6b, 0x5e];
/// Data that is neither status nor selection (frame times, the frames generated).
pub const DATA: Rgb = [0x8f, 0xa8, 0xff];

/// Radii: a panel, a card inset in one, a small chip; controls are pills (half their height).
pub const PANEL_R: f32 = 20.0;
pub const INSET_R: f32 = 12.0;
pub const CHIP_R: f32 = 8.0;

/// The type scale.
pub const SIZE_XS: f32 = 13.0;
pub const SIZE_S: f32 = 15.0;
pub const SIZE_M: f32 = 18.0;
pub const SIZE_L: f32 = 22.0;
pub const SIZE_XL: f32 = 28.0;
pub const SIZE_XXL: f32 = 36.0;

/// `over` laid on `under` at `t`.
pub fn mix(under: Rgb, over: Rgb, t: f32) -> Rgb {
    std::array::from_fn(|i| (f32::from(under[i]) + (f32::from(over[i]) - f32::from(under[i])) * t).round().clamp(0.0, 255.0) as u8)
}

/// The accent's soft ground over `under`.
pub fn accent_soft(under: Rgb) -> Rgb {
    mix(under, ACCENT, ACCENT_SOFT)
}

/// WCAG relative luminance of an sRGB colour.
pub fn luminance(c: Rgb) -> f32 {
    let lin = |v: u8| {
        let v = f32::from(v) / 255.0;
        if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * lin(c[0]) + 0.7152 * lin(c[1]) + 0.0722 * lin(c[2])
}

/// WCAG contrast ratio of two colours.
pub fn contrast(a: Rgb, b: Rgb) -> f32 {
    let (la, lb) = (luminance(a), luminance(b));
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every readable text level reads at 4.5:1 or better on the surfaces it is drawn on.
    #[test]
    fn text_levels_keep_their_contrast_on_every_surface() {
        for surface in [BG, PANEL, INSET, RAISED, HOVER] {
            // (The tertiary level is not drawn on a hovered control.)
            let levels: &[Rgb] = if surface == HOVER { &[TEXT, TEXT2] } else { &[TEXT, TEXT2, TEXT3] };
            for &text in levels {
                assert!(contrast(text, surface) >= 4.5, "{text:?} on {surface:?}: {}", contrast(text, surface));
            }
            for status in [SUCCESS, WARNING, DANGER, DATA] {
                assert!(contrast(status, surface) >= 4.5, "{status:?} on {surface:?}: {}", contrast(status, surface));
            }
        }
        // On the selected ground: the primary and secondary levels (the tertiary is not used there).
        for text in [TEXT, TEXT2] {
            assert!(contrast(text, accent_soft(PANEL)) >= 4.5);
        }
        assert!(contrast(ON_ACCENT, ACCENT) >= 4.5);
    }
}
