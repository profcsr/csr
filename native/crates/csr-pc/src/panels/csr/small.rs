//! F9's small panel in csr's look (the larp overlay's `painted/small.rs`, `paint_styled`): a pill
//! in the panels' colour and shade, each figure large and tabular with its label small beside it:
//! the frame rate, with frame generation the rate shown, then unless hidden the frame time and the
//! 1 % low, a hairline between them.

use super::perf::Snapshot;
use super::ui::canvas::Canvas;
use super::ui::text::{Face, Fonts};
use super::ui::theme;

/// How the small panel looks, from the player's panel options: the shade's strength, its colour
/// at the four corners, and whether the frame time and the 1 % low show.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Look {
    pub(crate) opacity: f32,
    pub(crate) colours: [[u8; 3]; 4],
    pub(crate) detail: bool,
    /// The corner the panels stand in, as the player set it: right, bottom; none for the
    /// side the panel option gives.
    pub(crate) corner: Option<[bool; 2]>,
}

/// The small panel for `s` at `k` pixels a unit of the 1080-line reference: its size and its
/// straight-alpha pixels.
pub(crate) fn paint(s: &Snapshot, _height: u32, k: f32, look: Look, fonts: &'static Fonts) -> (u32, u32, Vec<[u8; 4]>) {
    let sz = |v: f32| v * k;
    // Each group: the figure, its colour, and its label (before or after it).
    let mut groups: Vec<(String, [u8; 3], &str, bool)> = vec![(format!("{:.0}", s.fps), theme::TEXT, "FPS", false)];
    if let Some(shown) = s.shown {
        groups.push((shown.to_string(), theme::DATA, "FG", true));
    }
    if look.detail {
        groups.push((format!("{:.1}", s.frame_ms), theme::TEXT, "ms", false));
        if let Some(low) = s.low1_fps {
            groups.push((format!("{low:.0}"), theme::TEXT, "1%", true));
        }
    }
    let (fig, lab) = (sz(20.0), sz(12.0));
    let (pad, gap, inner) = (sz(16.0), sz(12.0), sz(5.0));
    let widths: Vec<(f32, f32)> = groups.iter().map(|g| (fonts.width(Face::Semibold, fig, 0.0, &g.0), fonts.width(Face::Medium, lab, sz(0.6), g.2))).collect();
    let content: f32 = widths.iter().map(|(a, b)| a + b + inner).sum::<f32>() + gap * 2.0 * (groups.len() as f32 - 1.0);
    let (w, h) = ((content + 2.0 * pad).ceil() as u32, sz(36.0).ceil() as u32);
    let mut c = Canvas::new(w.max(1), h.max(1), fonts);
    let frame = (0.0, 0.0, w as f32, h as f32);
    let shade = (0.9 * look.opacity).clamp(0.0, 1.0);
    c.round_gradient(frame, h as f32 / 2.0, look.colours, shade);
    c.outline(frame, h as f32 / 2.0, sz(1.0).max(1.0), [255, 255, 255], theme::LINE);
    let mid = h as f32 / 2.0;
    let mut x = pad;
    for (i, ((figure, ink, label, label_first), (fw, lw))) in groups.iter().zip(&widths).enumerate() {
        if i > 0 {
            x += gap;
            c.rect((x - sz(0.5), mid - sz(9.0), x + sz(0.5), mid + sz(9.0)), [255, 255, 255], theme::LINE_STRONG);
            x += gap;
        }
        let base = c.baseline(mid, Face::Semibold, fig);
        let draw_label = |c: &mut Canvas, at: f32| c.text(at, base, Face::Medium, lab, sz(0.6), theme::TEXT2, 1.0, label);
        if *label_first {
            draw_label(&mut c, x);
            x += lw + inner;
            c.text(x, base, Face::Semibold, fig, 0.0, *ink, 1.0, figure);
            x += fw;
        } else {
            c.text(x, base, Face::Semibold, fig, 0.0, *ink, 1.0, figure);
            x += fw + inner;
            draw_label(&mut c, x);
            x += lw;
        }
    }
    (c.w, c.h, c.px)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_small_panel_grows_with_what_it_says() {
        let fonts = super::super::ui::text::load().expect("the bundled fonts read");
        let look = Look { opacity: 0.5, colours: [[0; 3]; 4], detail: true, corner: None };
        let s = Snapshot { fps: 60.0, shown: None, frame_ms: 16.7, low1_fps: Some(50.0) };
        let (w, h, px) = paint(&s, 1080, 1.0, look, fonts);
        assert_eq!(px.len(), (w * h) as usize);
        let (more, ..) = paint(&Snapshot { shown: Some(120), ..s }, 1080, 1.0, look, fonts);
        let (less, ..) = paint(&s, 1080, 1.0, Look { detail: false, ..look }, fonts);
        assert!(more > w && less < w, "{less} {w} {more}");
    }
}
