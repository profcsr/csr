//! A [`Panel`] (rows of spans on a grid of columns) drawn in the overlay's style: a rounded
//! panel (a soft shadow under the menu and the toasts), the rows' bands as the theme draws them
//! and the spans in Inter, figures in JetBrains Mono, all tabular.
//!
//! The grid's columns still place the spans, so every panel keeps its layout: a span starts at
//! its column (or just past the span before it, the fonts being proportional), one that ends
//! at the panel's right edge is held against it, and a span is cut with "…" where it would run
//! into the next. Some spans are drawn as the controls they spell (the menus write them so for
//! the pixel font):
//!
//! - in a title row, `[Name]` and ` Name ` after the title are the tabs: a segmented control,
//!   the bracketed one picked;
//! - in a selected row, `[ Name ]` and `  Name  ` are buttons, the bracketed one focused;
//!   any other selected row is the cursor's: the accent's soft ground and its focus ring;
//! - `< value >` is a value being chosen: the value between two chevrons;
//! - a lone `*` before a label is the changed mark (a dot); a lone mark at a row's start
//!   followed by text (`!`, `i`, `*`: the toasts) is a round badge;
//! - a key's name (`F1`..`F12`) at a row's right edge is a key cap.

use super::super::{Band, Panel, Place, Row, Span, Tone};
use super::canvas::Canvas;
use super::text::{Face, Fonts};
use super::theme::{self, Rgb};

/// A look's measures at scale 1 (1080 lines, 96 DPI).
#[derive(Clone, Copy, Debug)]
struct Measures {
    cell: f32,
    body: f32,
    row: f32,
    title: f32,
    rule: f32,
    pad_x: f32,
    pad_y: f32,
    radius: f32,
    big: f32,
    /// Around the panel for its shadow.
    shadow: f32,
    /// The panel's alpha.
    alpha: f32,
}

const MENU: Measures =
    Measures { cell: 12.0, body: 16.0, row: 30.0, title: 52.0, rule: 13.0, pad_x: 24.0, pad_y: 12.0, radius: theme::PANEL_R, big: 40.0, shadow: 28.0, alpha: 1.0 };
const CORNER: Measures =
    Measures { cell: 9.0, body: 13.0, row: 21.0, title: 36.0, rule: 10.0, pad_x: 16.0, pad_y: 10.0, radius: 14.0, big: 30.0, shadow: 0.0, alpha: 0.92 };
const TOAST: Measures = Measures { shadow: 16.0, alpha: 0.97, ..CORNER };

fn measures(place: Place) -> Measures {
    match place {
        Place::Middle => MENU,
        Place::Toast => TOAST,
        Place::Corner | Place::Top => CORNER,
    }
}

fn row_height(band: &Band, m: &Measures) -> f32 {
    match band {
        Band::Title => m.title,
        Band::Rule => m.rule,
        Band::Bars(..) => 2.0 * m.row + 4.0,
        Band::Head => m.big * 1.3,
        Band::Meter { thick, .. } => f32::from(*thick).max(2.0) * 1.25 + 7.0,
        Band::Plain | Band::Selected => m.row,
    }
}

/// The panel's size at scale 1, without its shadow's room.
fn size(panel: &Panel, m: &Measures) -> (f32, f32) {
    let w = 2.0 * m.pad_x + f32::from(panel.columns) * m.cell;
    let h = 2.0 * m.pad_y + panel.rows.iter().map(|r| row_height(&r.band, m)).sum::<f32>();
    (w, h)
}

/// The scale `panel` is drawn at on an output `width` x `height` at `place` (`corner` is the
/// corner's scale of the pixel font, 3/4 at 96 DPI), or none if it does not fit even small.
pub(crate) fn scale(panel: &Panel, place: Place, (width, height): (u32, u32), corner: f32) -> Option<f32> {
    let m = measures(place);
    let (w, h) = size(panel, &m);
    let (w, h) = (w + 2.0 * m.shadow, h + 2.0 * m.shadow);
    match place {
        Place::Middle => {
            // As large as the output's height asks (1 at 1080 lines), down to fit inside 96 % of it.
            let k = (height as f32 / 1080.0).max(0.8).min(width as f32 * 0.96 / w).min(height as f32 * 0.96 / h);
            (k >= 0.55).then_some(k)
        }
        _ => {
            let inset = (16.0 * corner).round();
            fit_scale(corner / 0.75, (w, h), (width as f32 - 2.0 * inset, height as f32 - 2.0 * inset))
        }
    }
}

/// The least scale of a corner's panel, against the asked 1 at 96 DPI: smaller, its text cannot
/// be read, and the panel is not drawn.
const LEAST_CORNER: f32 = 0.5;

/// `asked`, or less where a panel `w` x `h` at it does not fit in `room`: the panel drawn
/// smaller rather than not at all. (Not drawn, the place kept the picture before it: F9's
/// medium panel, taller than the output at a high DPI or a stretched window, never showed and
/// the small one stood frozen in its place.) None under [`LEAST_CORNER`].
fn fit_scale(asked: f32, (w, h): (f32, f32), (room_w, room_h): (f32, f32)) -> Option<f32> {
    let k = asked.min(room_w / w.max(1.0)).min(room_h / h.max(1.0));
    (k >= LEAST_CORNER.min(asked)).then_some(k)
}

/// How a span is drawn: its face, size and colour.
fn style(tone: Tone, numeric: bool, selected: bool, label: bool) -> (Face, Rgb) {
    match tone {
        Tone::Heading => (if numeric { Face::MonoMedium } else { Face::Semibold }, theme::TEXT),
        Tone::Text if label && !selected => (Face::Regular, theme::TEXT2),
        Tone::Text => (if numeric { Face::Mono } else { Face::Regular }, theme::TEXT),
        Tone::Dim => (if numeric { Face::Mono } else { Face::Regular }, if selected { theme::TEXT2 } else { theme::TEXT3 }),
        Tone::Value => (if numeric { Face::MonoMedium } else { Face::Medium }, theme::TEXT),
        Tone::Fixed | Tone::Later => (if numeric { Face::Mono } else { Face::Medium }, theme::WARNING),
        Tone::Now => (if numeric { Face::Mono } else { Face::Medium }, theme::SUCCESS),
        Tone::Rgb(c) => (if numeric { Face::Mono } else { Face::Regular }, c),
    }
}

/// Whether `text` is mostly figures (drawn in the mono face): a figure, and no more letters
/// than figures.
fn numeric(text: &str) -> bool {
    let digits = text.chars().filter(char::is_ascii_digit).count();
    let letters = text.chars().filter(|c| c.is_alphabetic()).count();
    digits > 0 && digits >= letters
}

/// A span drawn as a control, from how the menus write it.
#[derive(Debug, PartialEq)]
enum Shape<'a> {
    Text(&'a str),
    /// A tab or a button: its name, and whether it is the one picked.
    Pick(&'a str, bool),
    /// A value being chosen.
    Choosing(&'a str),
    /// The changed mark.
    Dot,
    /// A toast's mark.
    Badge(&'a str),
    /// A key's name.
    Key(&'a str),
}

/// What span `i` of `row` is drawn as (`edge`: the panel's columns).
fn shape_of(row: &Row, i: usize, edge: u16) -> Shape<'_> {
    let s = &row.spans[i];
    let t = s.text.as_str();
    let trimmed = t.trim();
    let picks = matches!(row.band, Band::Title if i > 0) || row.band == Band::Selected && row.spans.iter().any(|s| s.text.starts_with("[ "));
    if picks && !trimmed.is_empty() {
        if let Some(name) = trimmed.strip_prefix('[').and_then(|r| r.strip_suffix(']')) {
            return Shape::Pick(name.trim(), true);
        }
        if t.starts_with(' ') && t.ends_with(' ') {
            return Shape::Pick(trimmed, false);
        }
    }
    if let Some(v) = t.strip_prefix("< ").and_then(|r| r.strip_suffix(" >")) {
        return Shape::Choosing(v);
    }
    if t == "*" && i > 0 {
        return Shape::Dot;
    }
    if s.column == 0 && i == 0 && row.spans.len() > 1 && t.chars().count() == 1 && !t.chars().all(char::is_alphanumeric) || t == "i" && s.column == 0 && row.spans.len() > 1 {
        return Shape::Badge(t);
    }
    let ends = s.column + csr_core::i18n::display_width(t) as u16 == edge;
    if ends && t.len() <= 3 && t.starts_with('F') && t[1..].parse::<u8>().is_ok_and(|n| (1..=12).contains(&n)) {
        return Shape::Key(t);
    }
    Shape::Text(t)
}

/// `panel` drawn for `place` at scale `k`: its size and straight-alpha pixels.
pub(crate) fn raster(panel: &Panel, place: Place, k: f32, fonts: &'static Fonts) -> (u32, u32, Vec<[u8; 4]>) {
    let m = measures(place);
    let (w0, h0) = size(panel, &m);
    let s = |v: f32| v * k;
    let margin = s(m.shadow).round();
    let (pw, ph) = (s(w0).round(), s(h0).round());
    let (width, height) = ((pw + 2.0 * margin) as u32, (ph + 2.0 * margin) as u32);
    let mut c = Canvas::new(width.max(1), height.max(1), fonts);
    let frame = (margin, margin, margin + pw, margin + ph);
    let radius = s(m.radius);
    if m.shadow > 0.0 {
        c.shadow(frame, radius, margin * 0.9, s(6.0), [0, 0, 0], 0.5);
    }
    c.round(frame, radius, theme::PANEL, m.alpha);
    c.outline(frame, radius, s(1.0).max(1.0), [255, 255, 255], theme::LINE);

    let left = margin + s(m.pad_x);
    let right = margin + pw - s(m.pad_x);
    let mut y = margin + s(m.pad_y);
    let body = s(m.body);
    let n = panel.rows.len();
    for (r, row) in panel.rows.iter().enumerate() {
        let rh = s(row_height(&row.band, &m));
        let (y0, y1) = (y, y + rh);
        let mid = (y0 + y1) / 2.0;
        match &row.band {
            Band::Title => {
                // A hairline under the title (none when the title is the panel's only row).
                if r + 1 < n {
                    c.rect((margin + s(1.0), y1 - s(1.0), margin + pw - s(1.0), y1), [255, 255, 255], theme::LINE);
                }
            }
            Band::Selected => {
                let buttons = row.spans.iter().any(|s| s.text.starts_with("[ "));
                if !buttons {
                    let gap = s(3.0);
                    let field = (left - s(10.0), y0 + gap, right + s(10.0), y1 - gap);
                    c.round(field, s(10.0), theme::accent_soft(theme::PANEL), 1.0);
                    let ring = (field.0 - gap, field.1 - gap, field.2 + gap, field.3 + gap);
                    c.outline(ring, s(10.0) + gap, s(2.0).max(1.5), theme::ACCENT, 1.0);
                }
            }
            Band::Rule => {
                let line = mid.round();
                c.rect((left, line, right, line + s(1.0).max(1.0)), [255, 255, 255], theme::LINE);
                y = y1;
                continue;
            }
            Band::Bars(bars, lines) => {
                let card = (left - s(4.0), y0 + s(2.0), right + s(4.0), y1 - s(2.0));
                c.round(card, s(8.0), theme::INSET, 1.0);
                let (gl, gr, gt, gb) = (left, right, card.1 + s(4.0), card.3 - s(3.0));
                let slot = s(3.0 * 0.75 * m.cell / CORNER.cell);
                let shown = bars.len().min(((gr - gl) / slot) as usize);
                let mut x = gr - shown as f32 * slot;
                for &(tall, tone) in &bars[bars.len() - shown..] {
                    let bar = (f32::from(tall) / 255.0 * (gb - gt)).max(if tall > 0 { s(1.0) } else { 0.0 });
                    let colour = match tone {
                        Tone::Fixed | Tone::Later => theme::WARNING,
                        Tone::Rgb(c) => c,
                        _ => theme::DATA,
                    };
                    c.rect((x, gb - bar, x + slot * 0.66, gb), colour, 0.9);
                    x += slot;
                }
                for &(at, colour) in lines {
                    let ly = (gb - f32::from(at) / 255.0 * (gb - gt)).round();
                    let mut x = gl;
                    while x < gr {
                        c.rect((x, ly, (x + s(4.0)).min(gr), ly + s(1.0).max(1.0)), colour, 0.75);
                        x += s(7.0);
                    }
                }
                y = y1;
                continue;
            }
            Band::Meter { parts, mark, thick } => {
                let th = s(f32::from(*thick).max(2.0) * 1.25).max(2.0);
                let track = (left, mid - th / 2.0, right, mid + th / 2.0);
                c.round(track, th / 2.0, [255, 255, 255], 0.10);
                let mut at = 0u64;
                let along = |v: u64| left + (right - left) * v as f32 / f32::from(u16::MAX);
                let mut segments = Vec::new();
                for &(len, colour) in parts {
                    let next = (at + u64::from(len)).min(u64::from(u16::MAX));
                    segments.push((along(at), along(next), colour));
                    at = next;
                }
                pill_segments(&mut c, track, &segments);
                if let Some(mark) = mark {
                    let x = along(u64::from(*mark)).min(right - s(1.0));
                    c.line((x, y0 + s(2.0)), (x, y1 - s(2.0)), s(2.0).max(1.5), theme::TEXT, 1.0);
                }
                y = y1;
                continue;
            }
            Band::Plain | Band::Head => {}
        }
        let legend = r > 0 && matches!(panel.rows[r - 1].band, Band::Bars(..));
        // A toast's key stands on the middle of its two lines, not on the hint's.
        let key_mid = (place == Place::Toast).then_some(margin + ph / 2.0);
        draw_spans(&mut c, panel, row, legend, (left, right), (y0, y1), key_mid, body, k, &m);
        y = y1;
    }
    (width, height, c.px)
}

/// The parts of a meter in its pill `track`, each `(from, to, colour)` along it: the pill's
/// shape over each part's stretch.
fn pill_segments(c: &mut Canvas, track: (f32, f32, f32, f32), parts: &[(f32, f32, Rgb)]) {
    let (x0, y0, x1, y1) = track;
    let r = (y1 - y0) / 2.0;
    for &(from, to, colour) in parts {
        if to <= from {
            continue;
        }
        // The part's pixels: covered by both the pill and the part's stretch.
        let (cx0, cx1) = ((from.floor() as i32).max(0), (to.ceil() as i32).min(c.w as i32));
        for y in (y0.floor() as i32).max(0)..(y1.ceil() as i32).min(c.h as i32) {
            for x in cx0..cx1 {
                let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                let qx = px.clamp(x0 + r, x1 - r);
                let d = ((px - qx).powi(2) + (py - (y0 + r)).powi(2)).sqrt() - r;
                let pill = (0.5 - d).clamp(0.0, 1.0);
                let along = (to.min(x as f32 + 1.0) - from.max(x as f32)).clamp(0.0, 1.0);
                let k = pill * along;
                if k > 0.0 {
                    c.blend_at(x, y, colour, k);
                }
            }
        }
    }
}

/// The spans of `row` between `left` and `right`, in the row `(y0, y1)`.
#[allow(clippy::too_many_arguments)]
#[allow(clippy::too_many_arguments)]
fn draw_spans(
    c: &mut Canvas,
    panel: &Panel,
    row: &Row,
    legend: bool,
    (left, right): (f32, f32),
    (y0, y1): (f32, f32),
    key_mid: Option<f32>,
    body: f32,
    k: f32,
    m: &Measures,
) {
    let s = |v: f32| v * k;
    let mid = (y0 + y1) / 2.0;
    let selected = row.band == Band::Selected;
    let head = row.band == Band::Head;
    let edge = panel.columns;
    let cell = s(m.cell);
    let mut order: Vec<usize> = (0..row.spans.len()).collect();
    order.sort_by_key(|&i| row.spans[i].column);
    // A span held against the right edge: it ends there, clear of the text before it by the
    // gap `Panel::fit` keeps, with words before it (a heading after a toast's mark is not).
    let end_of = |sp: &Span| sp.column + csr_core::i18n::display_width(&sp.text) as u16;
    let ends = |i: usize| {
        let sp = &row.spans[i];
        end_of(sp) == edge
            && row.spans.iter().any(|o| o.column < sp.column && o.text.trim().chars().count() > 1)
            && row.spans.iter().filter(|o| o.column < sp.column).all(|o| end_of(o) + super::super::FIT_GAP <= sp.column)
    };
    let has_value = order.iter().any(|&i| ends(i));
    // The segmented control of a title row: the tabs, held against the right edge together.
    if row.band == Band::Title {
        let tabs: Vec<(&str, bool)> = order
            .iter()
            .filter_map(|&i| match shape_of(row, i, edge) {
                Shape::Pick(name, picked) => Some((name, picked)),
                _ => None,
            })
            .collect();
        let title = order.iter().find(|&&i| matches!(shape_of(row, i, edge), Shape::Text(_))).map(|&i| &row.spans[i]);
        let mut tabs_left = right;
        if !tabs.is_empty() {
            let px = s(theme::SIZE_XS + 1.0);
            let (h, pad, inner) = (s(32.0), s(14.0), s(3.0));
            let widths: Vec<f32> = tabs.iter().map(|(t, p)| c.width(if *p { Face::Semibold } else { Face::Medium }, px, t) + 2.0 * pad).collect();
            let total = widths.iter().sum::<f32>() + 2.0 * inner;
            tabs_left = right - total;
            let track = (tabs_left, mid - h / 2.0, right, mid + h / 2.0);
            c.round(track, h / 2.0, theme::RAISED, 1.0);
            c.outline(track, h / 2.0, s(1.0).max(1.0), [255, 255, 255], theme::LINE);
            let mut x = tabs_left + inner;
            for ((name, picked), w) in tabs.iter().zip(&widths) {
                let seg = (x, mid - h / 2.0 + inner, x + w, mid + h / 2.0 - inner);
                if *picked {
                    c.round(seg, (seg.3 - seg.1) / 2.0, theme::ACCENT, 1.0);
                    c.text_mid(x + pad, mid, Face::Semibold, px, theme::ON_ACCENT, 1.0, name);
                } else {
                    c.text_mid(x + pad, mid, Face::Medium, px, theme::TEXT2, 1.0, name);
                }
                x += w;
            }
        }
        if let Some(t) = title {
            let px = s(theme::SIZE_M);
            let x = left;
            let room = tabs_left - s(16.0) - x;
            let shown = c.fitted(&t.text, Face::Semibold, px, room);
            c.text_mid(x, mid, Face::Semibold, px, theme::TEXT, 1.0, &shown);
        }
        return;
    }
    // Buttons: pills along the row from the first one's column.
    if selected && row.spans.iter().any(|s| s.text.starts_with("[ ")) {
        let px = s(theme::SIZE_S);
        let h = (y1 - y0 - s(4.0)).min(s(34.0));
        let mut x = left;
        for &i in &order {
            if let Shape::Pick(name, picked) = shape_of(row, i, edge) {
                let face = if picked { Face::Semibold } else { Face::Medium };
                let w = c.width(face, px, name) + s(32.0);
                let pill = (x, mid - h / 2.0, x + w, mid + h / 2.0);
                if picked {
                    c.round(pill, h / 2.0, theme::ACCENT, 1.0);
                    let g = s(3.0);
                    c.outline((pill.0 - g, pill.1 - g, pill.2 + g, pill.3 + g), h / 2.0 + g, s(2.0).max(1.5), theme::ACCENT, 1.0);
                    c.text_mid(x + s(16.0), mid, face, px, theme::ON_ACCENT, 1.0, name);
                } else {
                    c.round(pill, h / 2.0, theme::RAISED, 1.0);
                    c.outline(pill, h / 2.0, s(1.0).max(1.0), [255, 255, 255], theme::LINE_STRONG);
                    c.text_mid(x + s(16.0), mid, face, px, theme::TEXT, 1.0, name);
                }
                x += w + s(12.0);
            }
        }
        return;
    }
    let mut prev_end = f32::MIN;
    for (n, &i) in order.iter().enumerate() {
        let sp: &Span = &row.spans[i];
        if sp.text.trim().is_empty() {
            continue;
        }
        let first_big = head && n == 0;
        let numeric = numeric(&sp.text);
        let label = has_value && !ends(i) && !first_big;
        let (face, colour) = style(sp.tone, numeric, selected, label);
        // (Under a graph, the words in its bars' colours.)
        let colour = if legend && sp.tone == Tone::Value { theme::DATA } else { colour };
        let px = if first_big { s(m.big) } else if head { s(m.body + 2.0) } else { body };
        let face = if first_big { Face::Semibold } else { face };
        let grid_x = left + f32::from(sp.column) * cell;
        // Where the next span starts (its grid column, or against the edge), the room up to it.
        let next_x = order[n + 1..].iter().map(|&j| if ends(j) { right - c.width(Face::Mono, body, &row.spans[j].text) } else { left + f32::from(row.spans[j].column) * cell }).fold(right, f32::min);
        let baseline = if head { y1 - s(m.big * 0.3) } else { c.baseline(mid, Face::Regular, px) };
        match shape_of(row, i, edge) {
            Shape::Dot => {
                let r = s(3.0);
                c.disc(grid_x + cell / 2.0, mid, r, colour, 1.0);
                continue;
            }
            Shape::Badge(mark) => {
                let r = (y1 - y0) * 0.46;
                let (cx, cy) = (grid_x + r, mid);
                c.disc(cx, cy, r, colour, 0.22);
                let w = c.width(Face::Semibold, body, mark);
                c.text_mid(cx - w / 2.0, cy, Face::Semibold, body, colour, 1.0, mark);
                prev_end = cx + r;
                continue;
            }
            Shape::Key(key) => {
                let px = s(theme::SIZE_XS);
                let w = c.width(Face::MonoMedium, px, key) + s(12.0);
                let h = (y1 - y0) * 0.86;
                let mid = key_mid.unwrap_or(mid);
                let cap = (right - w, mid - h / 2.0, right, mid + h / 2.0);
                c.round(cap, s(theme::CHIP_R * 0.75), theme::RAISED, 1.0);
                c.outline(cap, s(theme::CHIP_R * 0.75), s(1.0).max(1.0), [255, 255, 255], theme::LINE_STRONG);
                c.text_mid(cap.0 + s(6.0), mid, Face::MonoMedium, px, theme::TEXT, 1.0, key);
                continue;
            }
            Shape::Choosing(value) => {
                let x = grid_x.max(prev_end + s(6.0));
                let ch = s(9.0);
                c.chevron(x + ch / 3.0, mid, ch, false, theme::ACCENT, 1.0);
                let room = next_x - s(8.0) - (x + ch + s(6.0)) - ch - s(6.0);
                let shown = c.fitted(value, face, px, room.max(0.0));
                let w = c.text(x + ch + s(6.0), baseline, face, px, 0.0, colour, 1.0, &shown);
                c.chevron(x + ch + s(12.0) + w + ch / 3.0, mid, ch, true, theme::ACCENT, 1.0);
                prev_end = x + 2.0 * ch + s(12.0) + w;
                continue;
            }
            Shape::Pick(name, picked) => {
                // (Only in rows the controls above did not take.)
                let face = if picked { Face::Semibold } else { face };
                let w = c.text(grid_x, baseline, face, px, 0.0, if picked { theme::TEXT } else { colour }, 1.0, name);
                prev_end = grid_x + w;
                continue;
            }
            Shape::Text(_) => {}
        }
        let w = c.width(face, px, &sp.text);
        let x = if ends(i) && !first_big { right - w } else if prev_end > f32::MIN { grid_x.max(prev_end + s(6.0)) } else { grid_x };
        let room = if ends(i) { right - (prev_end.max(left) + s(8.0)) } else { next_x - s(8.0) - x };
        // (The head's large figure is never cut: what follows it moves on.)
        let shown = if w <= room + 0.5 || first_big { sp.text.clone() } else { c.fitted(&sp.text, face, px, room.max(0.0)) };
        let x = if ends(i) && shown != sp.text { right - c.width(face, px, &shown) } else { x };
        let drawn = c.text(x, baseline, face, px, 0.0, colour, 1.0, &shown);
        prev_end = x + drawn;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn span(column: u16, text: &str, tone: Tone) -> Span {
        Span { column, text: text.into(), tone }
    }

    #[test]
    fn the_menus_spelling_is_read_as_controls() {
        let title = Row { band: Band::Title, spans: vec![span(1, "larp settings", Tone::Heading), span(40, "[Picture]", Tone::Value), span(51, " Controls ", Tone::Dim)] };
        assert_eq!(shape_of(&title, 0, 76), Shape::Text("larp settings"));
        assert_eq!(shape_of(&title, 1, 76), Shape::Pick("Picture", true));
        assert_eq!(shape_of(&title, 2, 76), Shape::Pick("Controls", false));
        let row = Row { band: Band::Selected, spans: vec![span(2, "Upscaler", Tone::Heading), span(1, "*", Tone::Later), span(34, "< FSR 4 >", Tone::Value)] };
        assert_eq!(shape_of(&row, 0, 76), Shape::Text("Upscaler"));
        assert_eq!(shape_of(&row, 1, 76), Shape::Dot);
        assert_eq!(shape_of(&row, 2, 76), Shape::Choosing("FSR 4"));
        let buttons = Row { band: Band::Selected, spans: vec![span(2, "[ Apply ]", Tone::Heading), span(13, "  Not now  ", Tone::Dim)] };
        assert_eq!(shape_of(&buttons, 0, 76), Shape::Pick("Apply", true));
        assert_eq!(shape_of(&buttons, 1, 76), Shape::Pick("Not now", false));
        let toast = Row { band: Band::Plain, spans: vec![span(0, "!", Tone::Rgb([1, 2, 3])), span(2, "Below 30 fps", Tone::Heading)] };
        assert_eq!(shape_of(&toast, 0, 30), Shape::Badge("!"));
        let hint = Row { band: Band::Plain, spans: vec![span(2, "F10: Recommended", Tone::Dim), span(27, "F10", Tone::Rgb([1, 2, 3]))] };
        assert_eq!(shape_of(&hint, 1, 30), Shape::Key("F10"));
        assert_eq!(shape_of(&hint, 0, 30), Shape::Text("F10: Recommended"));
        // A plain bracketed word outside a title or a selected row is text.
        let plain = Row { band: Band::Plain, spans: vec![span(0, "[x]", Tone::Text)] };
        assert_eq!(shape_of(&plain, 0, 76), Shape::Text("[x]"));
    }

    /// A corner's panel `plain` rows tall, with the medium panel's head, graph and VRAM bar.
    fn tall_panel(plain: usize) -> Panel {
        let mut rows = vec![
            Row { band: Band::Head, spans: vec![span(0, "60", Tone::Heading)] },
            Row { band: Band::Bars(vec![(100, Tone::Value); 120], Vec::new()), spans: Vec::new() },
            Row { band: Band::Meter { parts: vec![(30000, [1, 2, 3])], mark: Some(50000), thick: 4 }, spans: Vec::new() },
        ];
        rows.extend((0..plain).map(|_| Row { band: Band::Plain, spans: vec![span(0, "row", Tone::Dim)] }));
        Panel { columns: 30, rows }
    }

    #[test]
    fn a_corner_panel_taller_than_the_output_is_drawn_smaller_not_dropped() {
        let panel = tall_panel(60);
        let (_, h) = size(&panel, &CORNER);
        // At 1080 lines and the asked scale it is too tall: before, no scale (and the corner
        // kept the picture before it).
        assert!(h + 2.0 * 12.0 > 1080.0);
        let k = scale(&panel, Place::Corner, (1920, 1080), 0.75).expect("drawn smaller");
        assert!(k < 1.0 && h * k + 2.0 * 12.0 <= 1080.0 + 0.01);
        // At a scale it fits at, the scale asked.
        assert_eq!(scale(&tall_panel(10), Place::Corner, (1920, 1080), 0.75), Some(1.0));
        assert_eq!(scale(&tall_panel(10), Place::Corner, (1920, 1080), 1.125), Some(1.5));
        // Where only an unreadable size would fit: none.
        assert_eq!(scale(&panel, Place::Corner, (640, 200), 0.75), None);
    }

    #[test]
    fn the_medium_panel_at_its_tallest_fits_1080_lines() {
        // Every row the medium panel can have (`perf`'s sampler): 21 plain rows and the VRAM
        // pools' (13 pools, the heaps' free space and the memory no pool names), one each.
        let panel = tall_panel(21 + 15);
        let (_, h) = size(&panel, &CORNER);
        assert!(h <= 880.0, "{h}");
        assert_eq!(scale(&panel, Place::Corner, (1920, 1080), 0.75), Some(1.0));
        // At 125 % (the corner's scale 1 in eighths) it is drawn a little smaller, not dropped.
        assert!(scale(&panel, Place::Corner, (1920, 1080), 1.0).is_some_and(|k| k < 4.0 / 3.0));
    }

    #[test]
    fn figures_are_told_from_words() {
        assert!(numeric("16.7 ms"));
        assert!(numeric("46016 / 84251"));
        assert!(numeric("1280 x 720 (67%)"));
        assert!(!numeric("target 60"));
        assert!(!numeric("Frame time"));
    }
}
