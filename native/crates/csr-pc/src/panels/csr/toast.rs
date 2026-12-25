//! The engine's notices (an achievement, a picture taken, what a key just did) in csr's look:
//! a toast card at the middle of the top, as the larp overlay showed its achievement toasts
//! (`larp-gpu` `overlay/achievements.rs`): a badge and the head in the accent's tone, the text
//! under it, drawn by [`super::ui::grid`]. The same card stands at the right edge for the
//! performance alerts ([`super::alerts`]), fading in and out.

use std::sync::Arc;

use super::super::Pane;
use super::{Band, Panel, Place, Row, Span, Tone};

/// The toast's rows: with a head, the badge and the head over the text; without, the text.
pub(crate) fn panel(head: &str, text: &str) -> Panel {
    panel_with("*", head, text)
}

/// [`panel`] with a badge of its own (the alerts': `!` for an important one).
pub(crate) fn panel_with(badge: &str, head: &str, text: &str) -> Panel {
    let width = |s: &str| csr_core::i18n::display_width(s) as u16;
    let mut rows = Vec::new();
    if head.is_empty() {
        rows.push(Row { band: Band::Plain, spans: vec![Span { column: 0, text: text.to_owned(), tone: Tone::Text }] });
    } else {
        rows.push(Row {
            band: Band::Plain,
            spans: vec![Span { column: 0, text: badge.into(), tone: Tone::Value }, Span { column: 2, text: head.to_owned(), tone: Tone::Value }],
        });
        if !text.is_empty() {
            rows.push(Row { band: Band::Plain, spans: vec![Span { column: 2, text: text.to_owned(), tone: Tone::Text }] });
        }
    }
    let indent = if head.is_empty() { 0 } else { 2 };
    let columns = (width(head).max(width(text)) + indent + 1).clamp(16, 60);
    Panel { columns, rows }
}

/// Where a toast stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum At {
    /// The middle of the top, so many pixels below the margin (under another toast).
    Top(u32),
    /// The right edge, near the top (the performance alerts').
    Right,
}

/// The toast for a picture of `picture`, at the middle of its top; none where it cannot be drawn.
pub(crate) fn pane(head: &str, text: &str, picture: [u32; 2]) -> Option<Arc<Pane>> {
    pane_at(&panel(head, text), picture, At::Top(0), 4)
}

/// `panel` as a toast at `at`, its cover `quarters` of four (the fade's step); none where it cannot be drawn.
pub(crate) fn pane_at(panel: &Panel, picture: [u32; 2], at: At, quarters: u8) -> Option<Arc<Pane>> {
    let fonts = super::ui::text::ready()?;
    let [width, height] = picture;
    let scale = (height as f32 / 1080.0).max(0.5) * crate::settings::panel_scale();
    let k = super::ui::grid::scale(panel, Place::Toast, (width, height), 0.75 * scale)?;
    let (w, h, pixels) = super::ui::grid::raster(panel, Place::Toast, k, fonts);
    if w == 0 || h == 0 || w > width || h > height {
        return None;
    }
    let margin = (14 * height).div_ceil(941);
    let place = match at {
        At::Top(down) => [(width - w) / 2, (margin + down).min(height - h)],
        At::Right => [(width - w).saturating_sub(margin), (4 * margin).min(height - h)],
    };
    let mut texels = super::texels(&pixels);
    if quarters < 4 {
        texels = faded(&texels, quarters);
    }
    Some(Arc::new(Pane { at: place, size: [w, h], texels }))
}

/// Premultiplied texels at `quarters` of four of their cover.
fn faded(texels: &[u32], quarters: u8) -> Vec<u32> {
    let k = u32::from(quarters.min(4));
    texels
        .iter()
        .map(|&t| {
            let part = |shift: u32| ((t >> shift & 0xFF) * k / 4) << shift;
            part(24) | part(16) | part(8) | part(0)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_toast_has_its_head_over_its_text() {
        let p = super::panel("Achievement", "First steps");
        assert_eq!(p.rows.len(), 2);
        assert_eq!(p.rows[0].spans[1].text, "Achievement");
        assert_eq!(super::panel("", "Screenshot saved").rows.len(), 1);
        assert!(super::panel("", "x").columns >= 16);
        assert_eq!(super::panel_with("!", "Below 30 fps", "").rows[0].spans[0].text, "!");
    }

    #[test]
    fn a_fade_scales_every_part_of_a_texel() {
        assert_eq!(super::faded(&[0xFF80_4020], 2), vec![0x7F40_2010]);
        assert_eq!(super::faded(&[0xFF80_4020], 4), vec![0xFF80_4020]);
    }
}
