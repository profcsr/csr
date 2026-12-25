//! F10 in csr's look (the larp settings menu's new look, `larp-hle` `settings/look.rs` `paint`):
//! the game dimmed under a card, the wordmark and the tabs along its top (a segmented control with
//! the keys that turn it at both ends), the tab's rows on the left (a switch or the value between
//! its arrows with its place, "2/5"), what the row picked does in a well on the right (its help,
//! its values, the notes, and what the game runs at now), the menu's action bar and the keys at
//! its foot. Laid out on a 1920 x 1080 reference in a 16:9 area, painted on the processor only
//! when something changes.
//!
//! The rows, what they do and the keys are the engine's menu's (`super::super::f1`); it hands its
//! view here as a [`Look`]. Where it shows something this look has no drawing for (its text box,
//! its studio) it paints with its own look instead.

use super::super::f1::overlay::dmenu::{self, ActionBar, BarLine, BarSpot, EntryLook, Hit, Live, Mark, Waiting};
use super::ui::canvas::Canvas;
use super::ui::text::Face;
use super::ui::theme::{self, Rgb};

/// A row's control at the right of the list.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Control {
    /// Off or on, as a switch.
    Switch(bool),
    /// One of a list: the value, its place ("2/5") and both arrows.
    Choice,
    /// Done rather than set: the value is a button.
    Action,
}

/// A line of the list.
#[derive(Clone, Debug)]
pub(crate) enum Line {
    Heading(String),
    Row { label: String, value: String, values: Vec<String>, control: Control, dim: bool, pending: bool, tags: Vec<(String, Mark)> },
}

/// The look's own words in the language shown.
#[derive(Clone, Debug)]
pub(crate) struct Words {
    pub(crate) options: String,
    /// The foot's words and their keys: reset all (Y), default (X), switch tab (T), select (A), back (B).
    pub(crate) buttons: [(String, char); 5],
    pub(crate) reset_title: String,
    pub(crate) reset_text: String,
    pub(crate) yes: String,
    pub(crate) no: String,
    pub(crate) expert: String,
    pub(crate) search_hint: String,
}

/// What the menu shows, in csr's terms.
#[derive(Clone, Debug)]
pub(crate) struct Look {
    pub(crate) chinese: bool,
    pub(crate) title: String,
    pub(crate) tabs: Vec<String>,
    pub(crate) tab: usize,
    pub(crate) lines: Vec<Line>,
    /// The line picked (none while the bar or the header has the focus).
    pub(crate) picked: Option<usize>,
    pub(crate) help_title: String,
    pub(crate) help_text: String,
    pub(crate) options: Vec<(String, bool)>,
    pub(crate) choosing: Option<usize>,
    pub(crate) notes: Vec<String>,
    pub(crate) foot_note: Option<String>,
    pub(crate) pad: bool,
    pub(crate) playstation: bool,
    pub(crate) ask_reset: bool,
    pub(crate) see: u8,
    pub(crate) text: f32,
    pub(crate) words: Words,
    /// The header's control with the focus (the expert switch, the search).
    pub(crate) shortcut: Option<Hit>,
    pub(crate) expert: bool,
    pub(crate) search: Option<String>,
    pub(crate) live: Option<Live>,
    pub(crate) waiting: Option<Waiting>,
    pub(crate) bar: Option<ActionBar>,
}

/// A label the engine's menu writes in capitals, in csr's sentence case: the first letter a
/// capital, the rest small, names and short forms as they are written ("DUALSENSE HAPTICS" is
/// "DualSense haptics", "HDR PAPER WHITE" is "HDR paper white"). Any other text is as it is.
pub(crate) fn calm(text: &str) -> String {
    if !text.chars().any(|c| c.is_uppercase()) || text.chars().any(|c| c.is_lowercase()) {
        return text.to_owned();
    }
    const NAMES: [(&str, &str); 12] = [
        ("DUALSENSE", "DualSense"),
        ("PLAYSTATION", "PlayStation"),
        ("XBOX", "Xbox"),
        ("WINDOWS", "Windows"),
        ("XESS", "XeSS"),
        ("REBAR", "ReBAR"),
        ("NVIDIA", "NVIDIA"),
        ("DIRECTX", "DirectX"),
        ("VSYNC", "VSync"),
        ("RTX", "RTX"),
        ("SERIES", "Series"),
        ("INTEL", "Intel"),
    ];
    const SHORT: [&str; 34] = [
        "GPU", "CPU", "HDR", "FPS", "FSR", "DLSS", "RT", "VRAM", "RAM", "UI", "HUD", "TAA", "LOD", "MFG", "FG", "DS", "LB", "RB", "LT", "AMD", "CVV", "NIS", "DXR",
        "SDL", "HID", "PSO", "MSAA", "SSAO", "SSR", "DOF", "LMB", "RMB", "MIB", "GB",
    ];
    let mut out = String::with_capacity(text.len());
    let mut word = String::new();
    let mut first = true;
    let flush = |word: &mut String, out: &mut String, first: &mut bool| {
        if word.is_empty() {
            return;
        }
        let kept = NAMES.iter().find(|(w, _)| *w == word.as_str()).map(|(_, n)| (*n).to_owned()).or_else(|| {
            (SHORT.contains(&word.as_str()) || word.chars().any(|c| c.is_ascii_digit()) || word.chars().count() == 1 && !*first).then(|| word.clone())
        });
        let shown = kept.unwrap_or_else(|| {
            let small = word.to_lowercase();
            if *first {
                let mut c = small.chars();
                c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
            } else {
                small
            }
        });
        out.push_str(&shown);
        *first = false;
        word.clear();
    };
    for c in text.chars() {
        if c.is_alphanumeric() {
            word.push(c);
        } else {
            flush(&mut word, &mut out, &mut first);
            out.push(c);
        }
    }
    flush(&mut word, &mut out, &mut first);
    out
}

fn upper(text: &str, chinese: bool) -> String {
    if chinese { text.to_owned() } else { text.to_uppercase() }
}

/// The reference's measures scaled into the picture: `k` reference pixels to one, and the 16:9
/// area's corner.
#[derive(Clone, Copy)]
struct Geo {
    k: f32,
    ox: f32,
    oy: f32,
    /// The text's own scale.
    text: f32,
}

impl Geo {
    fn x(&self, v: f32) -> f32 {
        self.ox + v * self.k
    }
    fn y(&self, v: f32) -> f32 {
        self.oy + v * self.k
    }
    fn s(&self, v: f32) -> f32 {
        v * self.k
    }
    /// A type size of the reference, with the text's own scale.
    fn t(&self, v: f32) -> f32 {
        (v * self.k * self.text).max(9.0)
    }
}

const WHITE: Rgb = [255, 255, 255];

fn mark_colour(mark: Mark) -> Rgb {
    match mark {
        Mark::Good => theme::SUCCESS,
        Mark::Warn => theme::WARNING,
        Mark::Bad => theme::DANGER,
        Mark::Info => theme::DATA,
        Mark::Quiet => theme::TEXT3,
    }
}

/// A key's cap: its name in a small raised chip (a keyboard's) or a ring (a pad's button), ending
/// at `right`. Where it begins.
fn key_cap(c: &mut Canvas, geo: Geo, right: f32, mid: f32, key: &str, round: bool) -> f32 {
    let px = geo.t(12.5);
    let h = geo.s(26.0) * geo.text.min(1.2);
    if round && key.chars().count() <= 2 {
        let r = h / 2.0;
        c.disc(right - r, mid, r, theme::RAISED, 1.0);
        c.ring(right - r, mid, r - geo.s(0.75), geo.s(1.5).max(1.0), WHITE, theme::LINE_STRONG);
        let w = c.width(Face::Semibold, px, key);
        c.text_mid(right - r - w / 2.0, mid, Face::Semibold, px, theme::TEXT, 1.0, key);
        return right - 2.0 * r;
    }
    let w = c.width(Face::MonoMedium, px, key) + geo.s(14.0);
    let cap = (right - w, mid - h / 2.0, right, mid + h / 2.0);
    c.round(cap, geo.s(6.0), theme::RAISED, 1.0);
    c.outline(cap, geo.s(6.0), geo.s(1.0).max(1.0), WHITE, theme::LINE_STRONG);
    c.text_mid(cap.0 + geo.s(7.0), mid, Face::MonoMedium, px, theme::TEXT, 1.0, key);
    right - w
}

/// A pad button's or a key's name for one of the foot's letters.
fn key_name(key: char, pad: bool, playstation: bool) -> String {
    match (key, pad, playstation) {
        ('T', true, true) => "L1 / R1".into(),
        ('T', true, false) => "LB / RB".into(),
        ('T', false, _) => "Q / E".into(),
        ('A', true, true) => "CROSS".into(),
        ('B', true, true) => "CIRCLE".into(),
        ('X', true, true) => "SQUARE".into(),
        ('Y', true, true) => "TRIANGLE".into(),
        (k, true, false) => k.to_string(),
        ('A', ..) => "ENTER".into(),
        ('X', ..) => "SPACE".into(),
        ('Y', ..) => "F".into(),
        _ => "ESC".into(),
    }
}

/// A button's word and its key at the foot, ending at `right`. Where it begins.
fn foot_button(c: &mut Canvas, geo: Geo, right: f32, mid: f32, word: &str, key: char, pad: bool, playstation: bool) -> f32 {
    let name = key_name(key, pad, playstation);
    let x = key_cap(c, geo, right, mid, &name, pad && key != 'T');
    let px = geo.t(15.0);
    let w = c.width(Face::Medium, px, word);
    let at = x - geo.s(10.0) - w;
    c.text_mid(at, mid, Face::Medium, px, theme::TEXT2, 1.0, word);
    at
}

/// A switch: a pill track, accent when on, its knob at the end it is at.
fn switch(c: &mut Canvas, geo: Geo, right: f32, mid: f32, on: bool) -> f32 {
    let (w, h) = (geo.s(46.0), geo.s(26.0));
    let track = (right - w, mid - h / 2.0, right, mid + h / 2.0);
    if on {
        c.round(track, h / 2.0, theme::ACCENT, 1.0);
    } else {
        c.round(track, h / 2.0, theme::RAISED, 1.0);
        c.outline(track, h / 2.0, geo.s(1.0).max(1.0), WHITE, theme::LINE_STRONG);
    }
    let r = h / 2.0 - geo.s(3.0);
    let cx = if on { right - h / 2.0 } else { right - w + h / 2.0 };
    c.disc(cx, mid, r, if on { theme::TEXT } else { theme::TEXT2 }, 1.0);
    right - w
}

/// A focus ring around `r`.
fn focus_ring(c: &mut Canvas, geo: Geo, r: (f32, f32, f32, f32), radius: f32) {
    let g = geo.s(3.0);
    c.outline((r.0 - g, r.1 - g, r.2 + g, r.3 + g), radius + g, geo.s(2.0).max(1.5), theme::ACCENT, 1.0);
}

/// A row's control at the right of the list, ending at `right`, its middle at `mid`; the label's
/// end is `label_end`. Where it begins.
#[allow(clippy::too_many_arguments)]
fn draw_control(c: &mut Canvas, geo: Geo, control: Control, value: &str, values: &[String], mid: f32, right: f32, picked: bool, dim: bool, label_end: f32, yes_no: (&str, &str)) -> f32 {
    let px = geo.t(17.0);
    let ink = if dim { theme::TEXT3 } else { theme::TEXT };
    match control {
        Control::Switch(on) => {
            let x = switch(c, geo, right, mid, on);
            c.text_right(x - geo.s(14.0), mid, Face::Medium, px, if on { ink } else { theme::TEXT2 }, 1.0, if on { yes_no.0 } else { yes_no.1 })
        }
        Control::Action => {
            let label = c.fitted(value, Face::Semibold, geo.t(15.0), (right - label_end - geo.s(80.0)).max(geo.s(120.0)));
            let w = c.width(Face::Semibold, geo.t(15.0), &label) + geo.s(32.0);
            let h = geo.s(34.0);
            let pill = (right - w, mid - h / 2.0, right, mid + h / 2.0);
            c.round(pill, h / 2.0, if picked { theme::ACCENT } else { theme::RAISED }, 1.0);
            if !picked {
                c.outline(pill, h / 2.0, geo.s(1.0).max(1.0), WHITE, theme::LINE_STRONG);
            }
            c.text_mid(pill.0 + geo.s(16.0), mid, Face::Semibold, geo.t(15.0), if picked { theme::ON_ACCENT } else { ink }, 1.0, &label);
            pill.0
        }
        Control::Choice => {
            // The value between its arrows, its place in the list ("2/5") before it.
            let arrows = if picked { theme::ACCENT } else { theme::TEXT2 };
            let ch = geo.s(13.0);
            let many = values.len() > 1;
            let mut end = right;
            if many {
                c.chevron(right - ch / 3.0, mid, ch, true, arrows, 1.0);
                end -= ch + geo.s(14.0);
            }
            let at = values.iter().position(|v| v == value);
            let count = match (at, many) {
                (Some(i), true) => Some(format!("{}/{}", i + 1, values.len())),
                _ => None,
            };
            let count_w = count.as_ref().map_or(0.0, |t| c.width(Face::Mono, geo.t(13.0), t) + geo.s(18.0));
            let room = (end - geo.s(14.0) - count_w - label_end - geo.s(32.0)).max(geo.s(120.0));
            let shown = c.fitted(value, Face::Medium, px, room);
            let start = c.text_right(end, mid, Face::Medium, px, ink, 1.0, &shown);
            let mut left = start;
            if many {
                c.chevron(start - geo.s(14.0) - ch / 3.0, mid, ch, false, arrows, 1.0);
                left = start - geo.s(14.0) - ch;
            }
            if let Some(t) = count {
                left = c.text_right(left - geo.s(14.0), mid, Face::Mono, geo.t(13.0), theme::TEXT3, 1.0, &t);
            }
            left
        }
    }
}

/// The tags before a row's value, ending at `right`: small chips in their marks' colours.
fn draw_tags(c: &mut Canvas, geo: Geo, tags: &[(String, Mark)], mut right: f32, mid: f32, left_limit: f32) {
    let px = geo.t(12.0);
    for (text, mark) in tags.iter().rev() {
        let w = c.width(Face::Semibold, px, text) + geo.s(14.0);
        if right - w < left_limit {
            break;
        }
        let h = geo.s(22.0);
        let chip = (right - w, mid - h / 2.0, right, mid + h / 2.0);
        let colour = mark_colour(*mark);
        c.round(chip, geo.s(theme::CHIP_R), colour, 0.16);
        c.text_mid(chip.0 + geo.s(7.0), mid, Face::Semibold, px, colour, 1.0, text);
        right = chip.0 - geo.s(8.0);
    }
}

/// Whether csr's look can paint `v` (else the engine's look paints it: its studio).
pub(crate) fn paints(studio: bool) -> bool {
    super::on() && !studio && super::ui::text::ready().is_some()
}

/// The picture of `v` for an output `w` x `h`.
pub(crate) fn paint(v: &Look, w: u32, h: u32) -> Option<(u32, u32, Vec<[u8; 4]>)> {
    if w < 64 || h < 36 {
        return None;
    }
    let fonts = super::ui::text::ready()?;
    // (Clicks land on what the engine's look painted last: nothing of it shows now.)
    dmenu::forget();
    let mut c = Canvas::new(w, h, fonts);
    let k = (w as f32 / 1920.0).min(h as f32 / 1080.0);
    // (On a small output the type is held a little larger than the layout, to stay readable.)
    let small = (0.8 / k).clamp(1.0, 1.25);
    let geo = Geo { k, ox: (w as f32 - 1920.0 * k) / 2.0, oy: (h as f32 - 1080.0 * k) / 2.0, text: v.text * small };
    let t = csr_core::i18n::text;
    // The game under it dimmed, the card as solid as the see-through setting leaves it.
    let see = f32::from(v.see) / 100.0;
    c.fill(theme::BG, (1.0 - see) * 0.7);
    let card = (geo.x(72.0), geo.y(40.0), geo.x(1848.0), geo.y(1040.0));
    let radius = geo.s(theme::PANEL_R);
    c.shadow(card, radius, geo.s(36.0), geo.s(10.0), [0, 0, 0], 0.5 * (1.0 - see));
    c.round(card, radius, theme::PANEL, 1.0 - see * 0.35);
    c.outline(card, radius, geo.s(1.0).max(1.0), WHITE, theme::LINE);
    let hair = geo.s(1.0).max(1.0);

    // The wordmark ("csr" in the logo's face, the accent dot at its letters' top right) and the
    // menu's name beside it.
    let title_px = geo.t(26.0);
    let title_mid = geo.y(100.0);
    let cap = c.fonts.cap(Face::Semibold, title_px);
    let brand_px = cap * 1.08 / (c.fonts.x_height(Face::Brand, 1.0)).max(0.3);
    let word_w = c.text_mid(geo.x(120.0), title_mid, Face::Brand, brand_px, theme::TEXT, 1.0, "csr");
    let r = brand_px * 0.12;
    let ink_top = title_mid - c.fonts.x_height(Face::Brand, brand_px) / 2.0;
    let dot_x = geo.x(120.0) + word_w + brand_px * 0.06 + r;
    c.disc(dot_x, ink_top + r, r, theme::ACCENT, 1.0);
    let title_end = dot_x + r + geo.s(14.0) + c.text_mid(dot_x + r + geo.s(14.0), title_mid, Face::Semibold, title_px, theme::TEXT, 1.0, &v.title);
    // At the title's right: the expert switch, and the search's words while it is open.
    let mut hx = geo.x(1800.0);
    {
        let x = switch(&mut c, geo, hx, title_mid, v.expert);
        let wx = c.text_right(x - geo.s(12.0), title_mid, Face::Medium, geo.t(15.0), theme::TEXT2, 1.0, &v.words.expert);
        if v.shortcut == Some(Hit::Expert) {
            focus_ring(&mut c, geo, (wx - geo.s(8.0), title_mid - geo.s(18.0), hx + geo.s(4.0), title_mid + geo.s(18.0)), geo.s(18.0));
        }
        hx = wx - geo.s(28.0);
    }
    if let Some(words) = &v.search {
        let px = geo.t(15.0);
        let shown = if words.is_empty() { v.words.search_hint.clone() } else { format!("{words}|") };
        let room = (hx - title_end - geo.s(40.0)).max(geo.s(120.0)).min(geo.s(420.0));
        let shown = c.fitted(&shown, Face::Regular, px, room - geo.s(28.0));
        let bh = geo.s(36.0);
        let field = (hx - room, title_mid - bh / 2.0, hx, title_mid + bh / 2.0);
        c.round(field, bh / 2.0, theme::INSET, 1.0);
        c.outline(field, bh / 2.0, hair, WHITE, theme::LINE_STRONG);
        c.text_mid(field.0 + geo.s(14.0), title_mid, Face::Regular, px, if words.is_empty() { theme::TEXT3 } else { theme::TEXT }, 1.0, &shown);
        if v.shortcut == Some(Hit::Search) {
            focus_ring(&mut c, geo, field, bh / 2.0);
        }
    }

    // The tabs: a segmented control with the keys that turn it at both ends. What does not fit
    // is hidden; the strip slides so that the tab shown is in sight.
    let (ty0, ty1) = (geo.y(140.0), geo.y(184.0));
    let tmid = (ty0 + ty1) / 2.0;
    let (key_l, key_r) = match (v.pad, v.playstation) {
        (true, true) => ("L1", "R1"),
        (true, false) => ("LB", "RB"),
        _ => ("Q", "E"),
    };
    let key_l_w = c.width(Face::MonoMedium, geo.t(12.5), key_l) + geo.s(14.0);
    key_cap(&mut c, geo, geo.x(120.0) + key_l_w, tmid, key_l, false);
    let tab_px = geo.t(15.0);
    let (room0, room1) = (geo.x(120.0) + key_l_w + geo.s(12.0), geo.x(1800.0) - geo.s(64.0));
    let (pad_x, inner) = (geo.s(18.0), geo.s(4.0));
    let tab = v.tab.min(v.tabs.len().saturating_sub(1));
    let widths: Vec<f32> = v.tabs.iter().enumerate().map(|(i, n)| c.width(if i == tab { Face::Semibold } else { Face::Medium }, tab_px, n) + 2.0 * pad_x).collect();
    let mut starts = Vec::with_capacity(widths.len());
    let mut x = 0.0;
    for wd in &widths {
        starts.push(x);
        x += wd;
    }
    let row_len = x + 2.0 * inner;
    let room = room1 - room0;
    let shown_end = starts.get(tab).copied().unwrap_or(0.0) + widths.get(tab).copied().unwrap_or(0.0) + if tab + 1 < widths.len() { geo.s(56.0) } else { 0.0 } + 2.0 * inner;
    let shift = (shown_end - room).max(0.0).min((row_len - room).max(0.0));
    let strip = (room0, ty0, room0 + row_len.min(room), ty1);
    c.round(strip, (ty1 - ty0) / 2.0, theme::RAISED, 1.0);
    c.outline(strip, (ty1 - ty0) / 2.0, hair, WHITE, theme::LINE);
    c.clip(Some((strip.0 + inner, ty0, strip.2 - inner, ty1)));
    for (i, name) in v.tabs.iter().enumerate() {
        let x0 = room0 + inner + starts[i] - shift;
        let x1 = x0 + widths[i];
        if x1 <= room0 || x0 >= strip.2 {
            continue;
        }
        if i == tab {
            let seg = (x0, ty0 + inner, x1, ty1 - inner);
            c.round(seg, (seg.3 - seg.1) / 2.0, theme::ACCENT, 1.0);
            c.text_mid(x0 + pad_x, tmid, Face::Semibold, tab_px, theme::ON_ACCENT, 1.0, name);
        } else {
            c.text_mid(x0 + pad_x, tmid, Face::Medium, tab_px, theme::TEXT2, 1.0, name);
        }
    }
    c.clip(None);
    // More tabs past an end: a fade into the strip there.
    let fade = geo.s(40.0);
    for (hidden, from, to) in [(shift > 0.5, strip.0 + inner, strip.0 + inner + fade), (row_len - shift > room + 0.5, strip.2 - inner, strip.2 - inner - fade)] {
        if hidden {
            let steps = fade.ceil() as i32;
            for n in 0..steps {
                let f = n as f32 / steps as f32;
                let x = from + (to - from) * f;
                c.rect((x.min(x + 1.0), ty0 + inner, x.max(x + 1.0), ty1 - inner), theme::RAISED, 1.0 - f);
            }
        }
    }
    let key_r_end = (strip.2 + geo.s(12.0) + c.width(Face::MonoMedium, geo.t(12.5), key_r) + geo.s(14.0)).min(geo.x(1800.0));
    key_cap(&mut c, geo, key_r_end, tmid, key_r, false);
    c.rect((card.0 + hair, geo.y(208.0), card.2 - hair, geo.y(208.0) + hair), WHITE, theme::LINE);

    // The list: rows 56 high (the list scrolls), a section's eyebrow 44 high with 16 before it.
    let bar_shown = v.bar.is_some();
    let (top, bottom): (f32, f32) = (232.0, if bar_shown { 880.0 } else { 900.0 });
    let mut ys: Vec<(f32, f32)> = Vec::with_capacity(v.lines.len());
    let mut y = top;
    for (i, l) in v.lines.iter().enumerate() {
        let tall = if matches!(l, Line::Heading(_)) {
            if i > 0 {
                y += 16.0;
            }
            44.0
        } else {
            56.0
        };
        ys.push((y, y + tall));
        y += tall;
    }
    let content_end = y;
    let mut scroll: f32 = 0.0;
    if let Some(at) = v.picked
        && let Some(&(_, end)) = ys.get(at)
    {
        let first = if at > 0 && matches!(v.lines[at - 1], Line::Heading(_)) { at - 1 } else { at };
        if end > bottom {
            scroll = end - bottom;
        }
        if ys[first].0 - scroll < top {
            scroll = ys[first].0 - top;
        }
    }
    scroll = scroll.clamp(0.0, (content_end - bottom).max(0.0));
    let (lx0, lx1): (f32, f32) = (120.0, 1032.0);
    let yes_no = (t("menu.choice.on"), t("menu.choice.off"));
    let label_px = geo.t(17.0);
    let mut counter = (0, 0);
    for (i, (l, &(y0, y1))) in v.lines.iter().zip(&ys).enumerate() {
        if matches!(l, Line::Row { .. }) {
            counter.1 += 1;
            if Some(i) == v.picked {
                counter.0 = counter.1;
            }
        }
        let (y0, y1) = (y0 - scroll, y1 - scroll);
        if y0 < top - 0.5 || y1 > bottom + 0.5 {
            continue;
        }
        // A section's eyebrow is not left at the foot without its first row.
        if matches!(l, Line::Heading(_)) && ys.get(i + 1).is_some_and(|&(_, next)| next - scroll > bottom + 0.5) {
            continue;
        }
        let mid = geo.y((y0 + y1) / 2.0);
        match l {
            Line::Heading(title) => {
                let eyebrow = upper(title, v.chinese);
                c.text(geo.x(lx0 + 16.0), geo.y(y1 - 14.0), Face::Semibold, geo.t(12.5), geo.s(1.2), theme::TEXT3, 1.0, &eyebrow);
            }
            Line::Row { label, value, values, control, dim, pending, tags } => {
                let picked = Some(i) == v.picked;
                let field = (geo.x(lx0), geo.y(y0 + 4.0), geo.x(lx1), geo.y(y1 - 4.0));
                if picked {
                    c.round(field, geo.s(12.0), theme::accent_soft(theme::PANEL), 1.0);
                    focus_ring(&mut c, geo, field, geo.s(12.0));
                } else if matches!(v.lines.get(i + 1), Some(Line::Row { .. })) {
                    c.rect((geo.x(lx0 + 16.0), geo.y(y1) - hair, geo.x(lx1 - 16.0), geo.y(y1)), WHITE, theme::LINE);
                }
                if *pending {
                    c.disc(geo.x(lx0 + 8.0), mid, geo.s(3.5), theme::WARNING, 1.0);
                }
                let ink = if *dim { theme::TEXT3 } else { theme::TEXT };
                let label = c.fitted(label, Face::Regular, label_px, geo.s(500.0));
                let lw = c.text_mid(geo.x(lx0 + 20.0), mid, Face::Regular, label_px, ink, 1.0, &label);
                let label_end = geo.x(lx0 + 20.0) + lw;
                let start = draw_control(&mut c, geo, *control, value, values, mid, geo.x(lx1 - 20.0), picked, *dim, label_end, yes_no);
                draw_tags(&mut c, geo, tags, start - geo.s(14.0), mid, label_end + geo.s(16.0));
            }
        }
    }
    // Where the row picked is in the list, under it at the left: "17 / 24".
    let counter_y = if bar_shown { 905.0 } else { 930.0 };
    if counter.0 > 0 {
        let cy = geo.y(counter_y);
        let here = counter.0.to_string();
        let w = c.text_mid(geo.x(lx0 + 16.0), cy, Face::MonoMedium, geo.t(14.0), theme::TEXT, 1.0, &here);
        c.text_mid(geo.x(lx0 + 16.0) + w, cy, Face::Mono, geo.t(14.0), theme::TEXT3, 1.0, &format!(" / {}", counter.1));
    }
    // More above or below: a thin pill at the list's right, as long as the part shown.
    let total = content_end - top;
    if total > bottom - top + 0.5 {
        let (bx0, bx1) = (geo.x(1046.0), geo.x(1052.0));
        c.round((bx0, geo.y(top), bx1, geo.y(bottom)), geo.s(3.0), WHITE, 0.06);
        let shown = (bottom - top) / total;
        let t0 = top + (bottom - top) * (scroll / total);
        let t1 = (t0 + (bottom - top) * shown).min(bottom);
        c.round((bx0, geo.y(t0), bx1, geo.y(t1)), geo.s(3.0), theme::TEXT3, 1.0);
    }

    // What the row picked does, in a well on the right: its name, the help, the values (the one
    // set marked, the one the cursor is on while choosing ringed), the notes, then what the game
    // runs at and what waits for a restart. As tall as what it holds, up to the list's foot.
    #[allow(clippy::too_many_arguments)]
    fn put(c: &mut Canvas, draw: bool, ink: &mut f32, x: f32, mid: f32, face: Face, px: f32, colour: [u8; 3], a: f32, text: &str) {
        *ink = ink.max(c.baseline(mid, face, px));
        if draw {
            c.text_mid(x, mid, face, px, colour, a, text);
        }
    }
    let well_body = |c: &mut Canvas, draw: bool| -> f32 {
        let mut low = 0.0_f32;
        let (hx0, hx1): (f32, f32) = (1116.0, 1772.0);
        let room = geo.s(hx1 - hx0);
        let mut hy = top + 40.0;
        for l in c.wrap(&v.help_title, Face::Semibold, geo.t(22.0), room).into_iter().take(2) {
            put(c, draw, &mut low, geo.x(hx0), geo.y(hy), Face::Semibold, geo.t(22.0), theme::TEXT, 1.0, &l);
            hy += 32.0 * geo.text;
        }
        hy += 8.0;
        let help_px = geo.t(16.0);
        let step = 26.0 * geo.text;
        for l in c.wrap(&v.help_text, Face::Regular, help_px, room) {
            if hy > bottom - 24.0 {
                break;
            }
            put(c, draw, &mut low, geo.x(hx0), geo.y(hy), Face::Regular, help_px, theme::TEXT2, 1.0, &l);
            hy += step;
        }
        if v.options.len() > 1 && hy < bottom - 60.0 {
            hy += 18.0;
            let eyebrow = upper(&v.words.options, v.chinese);
            put(c, draw, &mut low, geo.x(hx0), geo.y(hy), Face::Semibold, geo.t(12.5), theme::TEXT3, 1.0, &eyebrow);
            hy += 34.0 * geo.text.min(1.3);
            let row = 34.0 * geo.text.min(1.3);
            for (n, (o, current)) in v.options.iter().enumerate() {
                if hy > bottom - 24.0 {
                    break;
                }
                let mid = geo.y(hy);
                if draw && v.choosing == Some(n) {
                    let pill = (geo.x(hx0 - 8.0), mid - geo.s(row / 2.0 - 2.0), geo.x(hx1), mid + geo.s(row / 2.0 - 2.0));
                    c.round(pill, (pill.3 - pill.1) / 2.0, theme::HOVER, 1.0);
                    focus_ring(c, geo, pill, (pill.3 - pill.1) / 2.0);
                }
                if draw && *current {
                    c.disc(geo.x(hx0 + 8.0), mid, geo.s(4.0), theme::ACCENT, 1.0);
                }
                let o = c.fitted(o, Face::Regular, help_px, room - geo.s(28.0));
                let (face, ink) = if *current { (Face::Semibold, theme::TEXT) } else { (Face::Regular, theme::TEXT2) };
                put(c, draw, &mut low, geo.x(hx0 + 24.0), mid, face, help_px, ink, 1.0, &o);
                hy += row;
            }
        }
        if !v.notes.is_empty() {
            hy += 14.0;
            for note in &v.notes {
                // A line after a tab: plain help under the warning.
                let (warn, plain) = note.split_once('\t').unwrap_or((note.as_str(), ""));
                for (part, ink, face) in [(warn, theme::WARNING, Face::Medium), (plain, theme::TEXT2, Face::Regular)] {
                    for l in c.wrap(part, face, geo.t(15.0), room) {
                        if hy > bottom - 20.0 {
                            break;
                        }
                        put(c, draw, &mut low, geo.x(hx0), geo.y(hy), face, geo.t(15.0), ink, 1.0, &l);
                        hy += 24.0 * geo.text;
                    }
                }
            }
        }
        // What waits for a restart.
        if let Some(wait) = &v.waiting
            && hy < bottom - 90.0
        {
            hy += 22.0;
            put(c, draw, &mut low, geo.x(hx0), geo.y(hy), Face::Semibold, geo.t(12.5), theme::WARNING, 1.0, &upper(&wait.title, v.chinese));
            hy += 28.0 * geo.text;
            for row in &wait.rows {
                if hy > bottom - 50.0 {
                    break;
                }
                let row = c.fitted(row, Face::Regular, geo.t(15.0), room);
                put(c, draw, &mut low, geo.x(hx0), geo.y(hy), Face::Regular, geo.t(15.0), theme::TEXT, 1.0, &row);
                hy += 24.0 * geo.text;
            }
            let how = c.fitted(&wait.how, Face::Regular, geo.t(14.0), room);
            put(c, draw, &mut low, geo.x(hx0), geo.y(hy), Face::Regular, geo.t(14.0), theme::TEXT3, 1.0, &how);
            hy += 24.0 * geo.text;
        }
        // What the game runs at now: the rate large, the line under it, and the card's memory.
        if let Some(live) = &v.live
            && hy < bottom - 110.0
        {
            hy += 26.0;
            put(c, draw, &mut low, geo.x(hx0), geo.y(hy), Face::Semibold, geo.t(12.5), theme::TEXT3, 1.0, &upper(&live.title, v.chinese));
            hy += 34.0 * geo.text;
            let fig = geo.t(30.0);
            let fw = c.width(Face::Semibold, fig, &live.figure);
            put(c, draw, &mut low, geo.x(hx0), geo.y(hy), Face::Semibold, fig, theme::TEXT, 1.0, &live.figure);
            let line = c.fitted(&live.line, Face::Regular, geo.t(15.0), room - fw - geo.s(16.0));
            put(c, draw, &mut low, geo.x(hx0) + fw + geo.s(14.0), geo.y(hy), Face::Regular, geo.t(15.0), theme::TEXT2, 1.0, &line);
            hy += 30.0 * geo.text;
            if let Some(part) = live.memory {
                let (x0, x1) = (geo.x(hx0), geo.x(hx1));
                let (y0, y1) = (geo.y(hy) - geo.s(3.0), geo.y(hy) + geo.s(3.0));
                if draw {
                    c.round((x0, y0, x1, y1), geo.s(3.0), theme::RAISED, 1.0);
                    let ink = if part > 0.9 { theme::WARNING } else { theme::DATA };
                    c.round((x0, y0, x0 + (x1 - x0) * part.clamp(0.0, 1.0), y1), geo.s(3.0), ink, 1.0);
                }
                low = low.max(y1);
                hy += 22.0 * geo.text;
            }
            if !live.memory_line.is_empty() {
                let mline = c.fitted(&live.memory_line, Face::Regular, geo.t(14.0), room);
                put(c, draw, &mut low, geo.x(hx0), geo.y(hy), Face::Regular, geo.t(14.0), theme::TEXT3, 1.0, &mline);
            }
        }
        low
    };
    let (well_top, well_bottom) = (geo.y(top), geo.y(bottom));
    let pad = geo.y(top + 40.0) - c.fonts.cap(Face::Semibold, geo.t(22.0)) / 2.0 - well_top;
    let ink = well_body(&mut c, false);
    let well = (geo.x(1088.0), well_top, geo.x(1800.0), (ink + pad).clamp(well_top + 2.0 * pad, well_bottom));
    c.round(well, geo.s(theme::INSET_R), theme::INSET, 1.0);
    c.outline(well, geo.s(theme::INSET_R), hair, WHITE, theme::LINE);
    c.clip(Some(well));
    well_body(&mut c, true);
    c.clip(None);

    // The action bar: the menus' triggers at the left, the zip link, close and save at the right.
    if let Some(bar) = &v.bar {
        paint_bar(&mut c, geo, bar, v.chinese, hair);
    }

    // The foot: what the menu says, and the keys.
    let foot_mid = geo.y(if bar_shown { 1004.0 } else { 986.0 });
    let mut right = geo.x(1800.0);
    for (word, key) in v.words.buttons.iter().rev() {
        right = foot_button(&mut c, geo, right, foot_mid, word, *key, v.pad, v.playstation);
        right -= geo.s(28.0);
    }
    if let Some(note) = &v.foot_note {
        let px = geo.t(15.0);
        let beside = right - geo.x(120.0);
        let (mid, room) = if c.width(Face::Medium, px, note) <= beside || bar_shown { (foot_mid, beside.max(geo.s(200.0))) } else { (geo.y(948.0), geo.s(1680.0)) };
        let note = c.fitted(note, Face::Medium, px, room);
        c.text_mid(geo.x(120.0), mid, Face::Medium, px, theme::WARNING, 1.0, &note);
    }

    // Reset the tab? A dialog over all of it.
    if v.ask_reset {
        c.rect((0.0, 0.0, w as f32, h as f32), theme::BG, 0.6);
        let dialog = (geo.x(600.0), geo.y(370.0), geo.x(1320.0), geo.y(700.0));
        c.shadow(dialog, radius, geo.s(40.0), geo.s(12.0), [0, 0, 0], 0.6);
        c.round(dialog, radius, theme::PANEL, 1.0);
        c.outline(dialog, radius, hair, WHITE, theme::LINE_STRONG);
        let room = geo.s(640.0);
        let mut yy = 410.0;
        for l in c.wrap(&v.words.reset_title, Face::Semibold, geo.t(28.0), room).into_iter().take(2) {
            c.text_mid(geo.x(640.0), geo.y(yy), Face::Semibold, geo.t(28.0), theme::TEXT, 1.0, &l);
            yy += 38.0 * geo.text;
        }
        yy += 8.0;
        for l in c.wrap(&v.words.reset_text, Face::Regular, geo.t(16.0), room).into_iter().take(5) {
            c.text_mid(geo.x(640.0), geo.y(yy), Face::Regular, geo.t(16.0), theme::TEXT2, 1.0, &l);
            yy += 26.0 * geo.text;
        }
        // The buttons: the answer on Enter (A) the accent, the other raised; each with its key.
        let mid = geo.y(648.0);
        let mut right = geo.x(1280.0);
        for (word, key, primary) in [(&v.words.yes, 'A', true), (&v.words.no, 'B', false)] {
            let px = geo.t(15.0);
            let name = key_name(key, v.pad, v.playstation);
            let kw = c.width(Face::MonoMedium, geo.t(12.5), &name) + geo.s(14.0);
            let ww = c.width(Face::Semibold, px, word);
            let bh = geo.s(44.0);
            let bw = ww + kw + geo.s(48.0);
            let pill = (right - bw, mid - bh / 2.0, right, mid + bh / 2.0);
            if primary {
                c.round(pill, bh / 2.0, theme::ACCENT, 1.0);
                c.text_mid(pill.0 + geo.s(20.0), mid, Face::Semibold, px, theme::ON_ACCENT, 1.0, word);
            } else {
                c.round(pill, bh / 2.0, theme::RAISED, 1.0);
                c.outline(pill, bh / 2.0, hair, WHITE, theme::LINE_STRONG);
                c.text_mid(pill.0 + geo.s(20.0), mid, Face::Semibold, px, theme::TEXT, 1.0, word);
            }
            key_cap(&mut c, geo, pill.2 - geo.s(14.0), mid, &name, v.pad && !v.playstation);
            right = pill.0 - geo.s(12.0);
        }
    }
    Some((w, h, c.px))
}

/// The action bar under the list, and the menu open from it over the list.
fn paint_bar(c: &mut Canvas, geo: Geo, bar: &ActionBar, chinese: bool, hair: f32) {
    let mid = geo.y(944.0);
    let bh = geo.s(34.0);
    let px = geo.t(14.0);
    let pill = |c: &mut Canvas, x0: f32, label: &str, focused: bool, primary: bool| -> f32 {
        let w = c.width(Face::Semibold, px, label) + geo.s(28.0);
        let r = (x0, mid - bh / 2.0, x0 + w, mid + bh / 2.0);
        c.round(r, bh / 2.0, if primary { theme::ACCENT } else { theme::RAISED }, 1.0);
        if !primary {
            c.outline(r, bh / 2.0, hair, WHITE, theme::LINE_STRONG);
        }
        c.text_mid(x0 + geo.s(14.0), mid, Face::Semibold, px, if primary { theme::ON_ACCENT } else { theme::TEXT }, 1.0, label);
        if focused {
            focus_ring(c, geo, r, bh / 2.0);
        }
        w
    };
    let mut x = geo.x(260.0);
    let mut spots: Vec<(BarSpot, f32)> = Vec::new();
    for (i, m) in bar.menus.iter().enumerate() {
        let label = match &m.prefix {
            Some(p) => format!("{p} {}", m.label),
            None => m.label.clone(),
        };
        spots.push((BarSpot::Menu(i), x));
        x += pill(c, x, &upper(&label, chinese), bar.focus == Some(BarSpot::Menu(i)), false) + geo.s(10.0);
    }
    // The right group, from the right edge: save (with its more), close, the zip link.
    let mut right = geo.x(1800.0);
    let words = [(BarSpot::SaveMore, "...".to_owned(), false), (BarSpot::Save, bar.save.clone(), true), (BarSpot::Close, bar.close.clone(), false), (BarSpot::Zip, bar.zip.clone(), false)];
    for (spot, label, primary) in words {
        if label.is_empty() {
            continue;
        }
        let label = upper(&label, chinese);
        let w = c.width(Face::Semibold, px, &label) + geo.s(28.0);
        right -= w;
        spots.push((spot, right));
        pill(c, right, &label, bar.focus == Some(spot), primary);
        right -= geo.s(10.0);
    }
    // The menu open: its lines over the bar, above its trigger.
    if let Some(open) = &bar.open {
        let entry_h = geo.s(34.0);
        let lines: Vec<&BarLine> = open.lines.iter().collect();
        let width = lines
            .iter()
            .map(|l| match l {
                BarLine::Entry { label, hint, .. } => c.width(Face::Medium, px, label) + if hint.is_empty() { 0.0 } else { c.width(Face::Regular, geo.t(13.0), hint) + geo.s(24.0) },
                BarLine::Divider => 0.0,
            })
            .fold(geo.s(open.min_width), f32::max)
            + geo.s(48.0);
        let height = lines.iter().map(|l| if matches!(l, BarLine::Divider) { geo.s(11.0) } else { entry_h }).sum::<f32>()
            + geo.s(12.0)
            + if open.header.is_some() { geo.s(26.0) } else { 0.0 };
        let from = spots.iter().find(|(s, _)| *s == open.from).map_or(geo.x(260.0), |(_, x)| *x);
        let x0 = from.min(geo.x(1800.0) - width);
        let y1 = mid - bh / 2.0 - geo.s(8.0);
        let panel = (x0, y1 - height, x0 + width, y1);
        c.shadow(panel, geo.s(12.0), geo.s(20.0), geo.s(6.0), [0, 0, 0], 0.5);
        c.round(panel, geo.s(12.0), theme::RAISED, 1.0);
        c.outline(panel, geo.s(12.0), hair, WHITE, theme::LINE_STRONG);
        let mut y = panel.1 + geo.s(6.0);
        if let Some(header) = &open.header {
            c.text_mid(x0 + geo.s(16.0), y + geo.s(13.0), Face::Semibold, geo.t(12.0), theme::TEXT3, 1.0, &upper(header, chinese));
            y += geo.s(26.0);
        }
        for (n, l) in lines.iter().enumerate() {
            match l {
                BarLine::Divider => {
                    c.rect((x0 + geo.s(12.0), y + geo.s(5.0), x0 + width - geo.s(12.0), y + geo.s(5.0) + hair), WHITE, theme::LINE_STRONG);
                    y += geo.s(11.0);
                }
                BarLine::Entry { label, hint, look } => {
                    let row = (x0 + geo.s(6.0), y, x0 + width - geo.s(6.0), y + entry_h);
                    let emid = y + entry_h / 2.0;
                    if open.focus == Some(n) {
                        c.round(row, geo.s(8.0), theme::accent_soft(theme::RAISED), 1.0);
                    }
                    let mut tx = x0 + geo.s(18.0);
                    match look {
                        EntryLook::Radio(on) => {
                            c.ring(tx + geo.s(5.0), emid, geo.s(5.0), geo.s(1.5), theme::TEXT2, 1.0);
                            if *on {
                                c.disc(tx + geo.s(5.0), emid, geo.s(3.0), theme::ACCENT, 1.0);
                            }
                            tx += geo.s(20.0);
                        }
                        EntryLook::UnderRadios => tx += geo.s(20.0),
                        _ => {}
                    }
                    let ink = if *look == EntryLook::Warn { theme::WARNING } else { theme::TEXT };
                    c.text_mid(tx, emid, Face::Medium, px, ink, 1.0, label);
                    if !hint.is_empty() {
                        c.text_right(row.2 - geo.s(12.0), emid, Face::Regular, geo.t(13.0), theme::TEXT3, 1.0, hint);
                    }
                    y += entry_h;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words() -> Words {
        Words {
            options: "Options".into(),
            buttons: [("RESET ALL".into(), 'Y'), ("DEFAULT".into(), 'X'), ("TAB".into(), 'T'), ("SELECT".into(), 'A'), ("BACK".into(), 'B')],
            reset_title: "Reset?".into(),
            reset_text: "All of this tab.".into(),
            yes: "Yes".into(),
            no: "No".into(),
            expert: "Expert".into(),
            search_hint: "Type to search".into(),
        }
    }

    fn look() -> Look {
        let row = |label: &str, control| Line::Row { label: label.into(), value: "On".into(), values: vec!["Off".into(), "On".into()], control, dim: false, pending: true, tags: vec![("restart".into(), Mark::Warn)] };
        Look {
            chinese: false,
            title: "Settings".into(),
            tabs: vec!["Display".into(), "Controls".into(), "HUD".into()],
            tab: 1,
            lines: vec![Line::Heading("Output".into()), row("Frame rate", Control::Choice), row("HDR", Control::Switch(true)), row("Export settings", Control::Action)],
            picked: Some(1),
            help_title: "Frame rate".into(),
            help_text: "The most frames a second.".into(),
            options: vec![("Off".into(), false), ("On".into(), true)],
            choosing: Some(0),
            notes: vec!["Takes effect at the next start.\tRestart from the bar.".into()],
            foot_note: Some("Saved".into()),
            pad: false,
            playstation: false,
            ask_reset: false,
            see: 0,
            text: 1.0,
            words: words(),
            shortcut: None,
            expert: true,
            search: Some("fr".into()),
            live: Some(Live { title: "Now".into(), figure: "60".into(), line: "fps".into(), memory: Some(0.5), memory_line: "5 / 10 GB".into() }),
            waiting: None,
            bar: None,
        }
    }

    #[test]
    fn the_menu_paints_the_whole_output_and_dims_the_game() {
        super::super::ui::text::load().expect("the bundled fonts read");
        let v = look();
        let (w, h, px) = paint(&v, 1280, 720).expect("painted");
        assert_eq!((w, h, px.len()), (1280, 720, 1280 * 720));
        // The corner outside the card: the dimmed game, half see-through.
        assert!(px[0][3] > 100 && px[0][3] < 255, "{:?}", px[0]);
        // Too small an output is not painted.
        assert!(paint(&v, 40, 30).is_none());
        // A pad's keys, a reset question and the action bar paint too.
        let bar = ActionBar { menus: vec![dmenu::Trigger { prefix: None, label: "Settings".into() }], zip: "Zip logs".into(), close: "Close".into(), save: "Save".into(), focus: Some(BarSpot::Menu(0)), open: None, save_data: None };
        let v = Look { pad: true, playstation: true, ask_reset: true, bar: Some(bar), picked: None, ..look() };
        assert!(paint(&v, 1920, 1080).is_some());
    }

    #[test]
    fn capitals_become_sentence_case_and_names_stay() {
        assert_eq!(calm("DUALSENSE HAPTICS"), "DualSense haptics");
        assert_eq!(calm("HDR (TURN ON WINDOWS HDR)"), "HDR (turn on Windows HDR)");
        assert_eq!(calm("FSR 4 INT8 MODEL"), "FSR 4 INT8 model");
        assert_eq!(calm("FPS AT THE TOP (F4)"), "FPS at the top (F4)");
        assert_eq!(calm("TEARING (NO VSYNC)"), "Tearing (no VSync)");
        assert_eq!(calm("Frame-rate cap"), "Frame-rate cap");
        assert_eq!(calm("帧率"), "帧率");
    }

    #[test]
    fn the_foot_names_the_keys_of_the_device_last_used() {
        assert_eq!(key_name('A', false, false), "ENTER");
        assert_eq!(key_name('A', true, false), "A");
        assert_eq!(key_name('A', true, true), "CROSS");
        assert_eq!(key_name('T', true, false), "LB / RB");
        assert_eq!(key_name('B', false, false), "ESC");
    }
}
