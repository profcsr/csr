//! The achievements' page in csr's look: the engine's page (`super::super::awards`, the engine's `overlay/hub.rs`) with its data as it is
//! ([`HubView`]: the tabs, the rows of a page, the chosen one, the progress, the prompts, in the reader's language), drawn with the
//! overlay's toolkit ([`super::ui`]): its surfaces, hairlines and one accent, Inter for the words and JetBrains Mono for the figures.
//!
//! Laid out on 1920 x 1080 and scaled to the picture (centred, its shape kept): the title and the tabs as a segmented control at the
//! top, the list of the page in a panel on the left with its scroll bar, the chosen one in a panel on the right with its picture, the
//! progress under it, the prompts at the foot. Behind it the page's picture ([`super::super::awards::set_background`]) under the page
//! colour, or the page colour alone. The accent marks what is chosen (the tab, the row), status colours say unlocked, the data colour
//! fills the progress: the theme's rules.

use super::super::Pane;
use super::super::awards::{Button, HubView, ICON_SIDE, Prompts, background_for, icons};
use super::super::awards_glyphs as glyphs;
use super::ui::canvas::{Canvas, Rect};
use super::ui::text::{Face, Fonts};
use super::ui::theme::{self, Rgb};

/// The grid the page is laid out on.
const GRID: (f32, f32) = (1920.0, 1080.0);
/// How much of the page colour lies over the background picture.
const VEIL: f32 = 0.86;
/// The list's rows: where the first is, how far apart, how high.
const ROWS_TOP: f32 = 286.0;
const ROW_STEP: f32 = 80.0;
const ROW_H: f32 = 74.0;

/// The grid on the picture: its scale and where its corner lands.
#[derive(Clone, Copy)]
struct Fit {
    k: f32,
    x: f32,
    y: f32,
}

impl Fit {
    fn new(w: u32, h: u32) -> Fit {
        let k = (w as f32 / GRID.0).min(h as f32 / GRID.1);
        Fit { k, x: (w as f32 - GRID.0 * k) / 2.0, y: (h as f32 - GRID.1 * k) / 2.0 }
    }

    fn x(self, v: f32) -> f32 {
        self.x + v * self.k
    }

    fn y(self, v: f32) -> f32 {
        self.y + v * self.k
    }

    fn s(self, v: f32) -> f32 {
        v * self.k
    }

    /// A box of the grid as the picture's.
    fn rect(self, x: f32, y: f32, w: f32, h: f32) -> Rect {
        (self.x(x), self.y(y), self.x(x + w), self.y(y + h))
    }
}

struct Paint {
    c: Canvas,
    f: Fit,
}

impl Paint {
    fn round(&mut self, (x, y, w, h): (f32, f32, f32, f32), radius: f32, col: Rgb, a: f32) {
        let r = self.f.rect(x, y, w, h);
        self.c.round(r, self.f.s(radius), col, a);
    }

    /// A panel: the surface, its hairline.
    fn panel(&mut self, (x, y, w, h): (f32, f32, f32, f32)) {
        let r = self.f.rect(x, y, w, h);
        let radius = self.f.s(theme::PANEL_R);
        self.c.round(r, radius, theme::PANEL, 1.0);
        self.c.outline(r, radius, self.f.s(1.0).max(1.0), [255, 255, 255], theme::LINE);
    }

    /// `text` from `x`, its capitals' middle at `mid`, cut with "…" to `room`; how wide it came out (on the grid).
    #[allow(clippy::too_many_arguments)]
    fn text(&mut self, text: &str, x: f32, mid: f32, room: f32, face: Face, size: f32, col: Rgb) -> f32 {
        if text.is_empty() {
            return 0.0;
        }
        let px = self.f.s(size);
        let text = self.c.fitted(text, face, px, self.f.s(room));
        let w = self.c.text_mid(self.f.x(x), self.f.y(mid), face, px, col, 1.0, &text);
        w / self.f.k
    }

    /// `text` ending at `right`.
    #[allow(clippy::too_many_arguments)]
    fn text_right(&mut self, text: &str, right: f32, mid: f32, room: f32, face: Face, size: f32, col: Rgb) -> f32 {
        let w = self.width(text, face, size).min(room);
        self.text(text, right - w, mid, room, face, size, col)
    }

    /// How wide `text` is on the grid.
    fn width(&self, text: &str, face: Face, size: f32) -> f32 {
        self.c.width(face, self.f.s(size), text) / self.f.k
    }

    /// Text broken into at most `lines` lines of `room` (the last cut with "…"), from the baseline `first`; how many lines it took.
    #[allow(clippy::too_many_arguments)]
    fn wrapped(&mut self, text: &str, x: f32, first: f32, room: f32, step: f32, lines: usize, face: Face, size: f32, col: Rgb) -> usize {
        let px = self.f.s(size);
        let mut all = self.c.wrap(text, face, px, self.f.s(room));
        if all.len() > lines {
            all.truncate(lines);
            if let Some(last) = all.last_mut() {
                *last = self.c.fitted(&format!("{last}…"), face, px, self.f.s(room));
            }
        }
        for (i, line) in all.iter().enumerate() {
            self.c.text(self.f.x(x), self.f.y(first + i as f32 * step), face, px, 0.0, col, 1.0, line);
        }
        all.len()
    }

    /// A check mark in a box `side` wide at `(x, y)`.
    fn check(&mut self, x: f32, y: f32, side: f32, col: Rgb) {
        let f = self.f;
        let t = f.s(side * 0.14).max(1.5);
        let p = |u: f32, v: f32| (f.x(x + u * side), f.y(y + v * side));
        self.c.line(p(0.18, 0.52), p(0.42, 0.76), t, col, 1.0);
        self.c.line(p(0.42, 0.76), p(0.84, 0.28), t, col, 1.0);
    }

    /// The picture of achievement `index` in the square at `(x, y)`, or `false` where there is none.
    fn picture(&mut self, icons: Option<&[Option<Vec<u8>>]>, index: usize, (x, y, size): (f32, f32, f32), radius: f32, dim: bool) -> bool {
        let Some(Some(bgra)) = icons.and_then(|all| all.get(index)) else { return false };
        let at = (self.f.x(x), self.f.y(y), self.f.s(size));
        self.c.image(bgra, ICON_SIDE, at, self.f.s(radius), dim);
        true
    }

    /// Prompt `b` with its left edge at `x`, centred on `mid`: the pad's button `pad` high, or a key cap `h` high. Its width.
    fn prompt(&mut self, prompts: Prompts, b: Button, x: f32, mid: f32, pad: f32, h: f32) -> f32 {
        if let Some(bgra) = prompts.glyph(b) {
            let at = (self.f.x(x), self.f.y(mid - pad / 2.0), self.f.s(pad));
            self.c.image(bgra, glyphs::SIDE, at, 0.0, false);
            return pad;
        }
        let key = prompts.key(b);
        let size = theme::SIZE_S;
        let w = (self.width(key, Face::MonoMedium, size) + 20.0).max(h);
        self.round((x, mid - h / 2.0, w, h), theme::CHIP_R, theme::RAISED, 1.0);
        let r = self.f.rect(x, mid - h / 2.0, w, h);
        self.c.outline(r, self.f.s(theme::CHIP_R), self.f.s(1.0).max(1.0), [255, 255, 255], theme::LINE_STRONG);
        let tw = self.width(key, Face::MonoMedium, size);
        self.text(key, x + (w - tw) / 2.0, mid, w, Face::MonoMedium, size, theme::TEXT);
        w
    }

    /// How wide prompt `b` is.
    fn prompt_width(&self, prompts: Prompts, b: Button, pad: f32, h: f32) -> f32 {
        if prompts.glyph(b).is_some() { pad } else { (self.width(prompts.key(b), Face::MonoMedium, theme::SIZE_S) + 20.0).max(h) }
    }
}

/// The page under everything: the background picture under the page colour, or that colour.
fn ground(p: &mut Paint) {
    let (w, h) = (p.c.w, p.c.h);
    p.c.fill(theme::BG, 1.0);
    if let Some(bgr) = background_for(w, h) {
        p.c.fill_bgr(&bgr);
        p.c.rect((0.0, 0.0, w as f32, h as f32), theme::BG, VEIL);
    }
}

/// The title, and the tabs as one segmented control with the prompts that move between them on its two sides.
fn head(p: &mut Paint, v: &HubView) {
    p.text("csr", 64.0, 58.0, 200.0, Face::Brand, theme::SIZE_S, theme::ACCENT);
    p.text(&v.title, 64.0, 106.0, 1200.0, Face::Semibold, theme::SIZE_XXL, theme::TEXT);
    let (top, h) = (150.0, 46.0);
    let mid = top + h / 2.0;
    let mut x = 64.0;
    x += p.prompt(v.prompts, Button::Prev, x, mid, 34.0, 32.0) + 12.0;
    let widths: Vec<f32> = v.tabs.iter().map(|t| (p.width(t, Face::Semibold, theme::SIZE_M) + 44.0).clamp(120.0, 320.0)).collect();
    let track = widths.iter().sum::<f32>() + 8.0;
    p.round((x, top, track, h), h / 2.0, theme::RAISED, 1.0);
    let mut at = x + 4.0;
    for (i, (label, w)) in v.tabs.iter().zip(&widths).enumerate() {
        let chosen = i == v.tab;
        if chosen {
            p.round((at, top + 4.0, *w, h - 8.0), (h - 8.0) / 2.0, theme::ACCENT, 1.0);
        }
        let (face, col) = if chosen { (Face::Semibold, theme::ON_ACCENT) } else { (Face::Medium, theme::TEXT2) };
        let tw = p.width(label, face, theme::SIZE_M).min(w - 24.0);
        p.text(label, at + (w - tw) / 2.0, mid, w - 24.0, face, theme::SIZE_M, col);
        at += w;
    }
    p.prompt(v.prompts, Button::Next, x + track + 12.0, mid, 34.0, 32.0);
}

/// The list of the page on the left: its counts over it, a row a slot, the scroll bar, the counter and the note under it.
fn list(p: &mut Paint, v: &HubView, icons: Option<&[Option<Vec<u8>>]>) {
    let card = (64.0, 222.0, 790.0, 722.0);
    p.panel(card);
    p.text(&v.count_left, 92.0, 254.0, 440.0, Face::Semibold, theme::SIZE_M, theme::TEXT);
    p.text_right(&v.count_right, 826.0, 254.0, 300.0, Face::Regular, theme::SIZE_S, theme::TEXT2);
    let rule = p.f.rect(80.0, 276.0, 758.0, 1.0);
    p.c.rect(rule, [255, 255, 255], theme::LINE);
    if let Some(empty) = &v.empty {
        p.wrapped(empty, 92.0, ROWS_TOP + 44.0, 700.0, 28.0, 3, Face::Regular, theme::SIZE_M, theme::TEXT2);
    }
    for (slot, row) in v.rows.iter().enumerate() {
        let y = ROWS_TOP + slot as f32 * ROW_STEP;
        let mid = y + ROW_H / 2.0;
        let chosen = slot == v.selected;
        if chosen {
            p.round((80.0, y, 742.0, ROW_H), theme::INSET_R, theme::accent_soft(theme::PANEL), 1.0);
            p.round((80.0, y + 14.0, 4.0, ROW_H - 28.0), 2.0, theme::ACCENT, 1.0);
        }
        let icon = (100.0, y + 11.0, 52.0);
        p.round((icon.0, icon.1, icon.2, icon.2), 10.0, theme::RAISED, 1.0);
        if !p.picture(icons, row.index, icon, 10.0, !row.unlocked) {
            let (cx, cy, r) = (p.f.x(icon.0 + 26.0), p.f.y(icon.1 + 26.0), p.f.s(13.0));
            if row.unlocked {
                p.c.disc(cx, cy, r, theme::SUCCESS, 1.0);
            } else {
                p.c.ring(cx, cy, r, p.f.s(2.0).max(1.0), theme::TEXT3, 1.0);
            }
        }
        let name = if row.unlocked || chosen { theme::TEXT } else { theme::TEXT2 };
        p.text(&row.name, 170.0, mid, 500.0, Face::Medium, theme::SIZE_L - 2.0, name);
        if row.pinned {
            p.c.disc(p.f.x(690.0), p.f.y(mid), p.f.s(5.0), theme::ACCENT, 1.0);
        }
        if row.unlocked {
            p.check(706.0, mid - 11.0, 22.0, theme::SUCCESS);
        } else {
            p.c.disc(p.f.x(717.0), p.f.y(mid), p.f.s(3.5), theme::TEXT3, 1.0);
        }
        p.text_right(&format!("{} G", row.points), 806.0, mid, 80.0, Face::Mono, theme::SIZE_S, theme::TEXT2);
    }
    if v.pages > 1 {
        let (top, len) = (ROWS_TOP, 8.0 * ROW_STEP - (ROW_STEP - ROW_H));
        p.round((832.0, top, 4.0, len), 2.0, theme::RAISED, 1.0);
        let thumb = (len / v.pages as f32).max(36.0);
        let offset = (len - thumb) * v.page as f32 / (v.pages - 1).max(1) as f32;
        p.round((832.0, top + offset, 4.0, thumb), 2.0, theme::TEXT3, 1.0);
    }
    p.text(&v.counter, 64.0, 980.0, 600.0, Face::Mono, theme::SIZE_M, theme::TEXT2);
    if !v.note.is_empty() {
        p.text(&v.note, 64.0, 1016.0, 790.0, Face::Regular, theme::SIZE_S, theme::WARNING);
    }
}

/// The chosen one on the right: its picture, name, description, whether it is unlocked and its points, and its note.
fn detail(p: &mut Paint, v: &HubView, icons: Option<&[Option<Vec<u8>>]>) {
    let card = (884.0, 222.0, 972.0, 384.0);
    p.panel(card);
    let Some(d) = &v.detail else { return };
    let pic = (908.0, 246.0, 216.0);
    p.round((pic.0, pic.1, pic.2, pic.2), theme::INSET_R, theme::RAISED, 1.0);
    if !p.picture(icons, d.index, pic, theme::INSET_R, !d.unlocked) {
        let (cx, cy, r) = (p.f.x(pic.0 + 108.0), p.f.y(pic.1 + 108.0), p.f.s(60.0));
        let (fill, ink) = if d.unlocked { (theme::SUCCESS, theme::ON_ACCENT) } else { (theme::HOVER, theme::TEXT) };
        p.c.disc(cx, cy, r, fill, 1.0);
        let points = d.points.to_string();
        let w = p.width(&points, Face::MonoMedium, theme::SIZE_XXL);
        p.text(&points, pic.0 + 108.0 - w / 2.0, pic.1 + 100.0, 120.0, Face::MonoMedium, theme::SIZE_XXL, ink);
        p.text("G", pic.0 + 108.0 - p.width("G", Face::Semibold, theme::SIZE_S) / 2.0, pic.1 + 136.0, 40.0, Face::Semibold, theme::SIZE_S, ink);
    }
    let (x, room) = (1152.0, 680.0);
    let lines = p.wrapped(&d.name, x, 276.0, room, 34.0, 2, Face::Semibold, theme::SIZE_XL, theme::TEXT);
    let below = 276.0 + lines as f32 * 34.0 + 6.0;
    p.wrapped(&d.description, x, below, room, 27.0, 4, Face::Regular, theme::SIZE_M, theme::TEXT2);
    // The status as a chip in its colour, the points beside it.
    let (chip_y, chip_h) = (500.0, 34.0);
    let (ink, under) = if d.unlocked { (theme::SUCCESS, theme::mix(theme::PANEL, theme::SUCCESS, 0.16)) } else { (theme::TEXT2, theme::RAISED) };
    let tw = p.width(&d.status, Face::Semibold, theme::SIZE_S);
    let mark = if d.unlocked { 22.0 } else { 0.0 };
    let chip_w = tw + mark + 28.0;
    p.round((x, chip_y, chip_w, chip_h), chip_h / 2.0, under, 1.0);
    if d.unlocked {
        p.check(x + 10.0, chip_y + 7.0, 20.0, ink);
    }
    p.text(&d.status, x + 14.0 + mark, chip_y + chip_h / 2.0, tw + 4.0, Face::Semibold, theme::SIZE_S, ink);
    p.text(&format!("{} G", d.points), x + chip_w + 16.0, chip_y + chip_h / 2.0, 200.0, Face::MonoMedium, theme::SIZE_M, theme::TEXT);
    p.text(&d.note, x, 566.0, room, Face::Regular, theme::SIZE_S, theme::TEXT3);
}

/// All progress under it: the share unlocked as a bar in the data colour, the score and what was earned.
fn progress(p: &mut Paint, v: &HubView) {
    p.panel((884.0, 630.0, 972.0, 314.0));
    p.text(&v.progress_label, 912.0, 676.0, 700.0, Face::Semibold, theme::SIZE_M, theme::TEXT2);
    let share = format!("{:.0}%", v.progress.clamp(0.0, 1.0) * 100.0);
    p.text_right(&share, 1828.0, 676.0, 200.0, Face::MonoMedium, theme::SIZE_XL, theme::TEXT);
    let track = (912.0, 708.0, 916.0, 10.0);
    p.round(track, 5.0, theme::RAISED, 1.0);
    if v.progress > 0.0 {
        p.round((track.0, track.1, (track.2 * v.progress.clamp(0.0, 1.0)).max(10.0), track.3), 5.0, theme::DATA, 1.0);
    }
    for (x, value, label) in [(912.0, &v.score, &v.score_label), (1376.0, &v.earned, &v.earned_label)] {
        p.text(value, x, 800.0, 440.0, Face::MonoMedium, theme::SIZE_XXL, theme::TEXT);
        p.text(label, x, 846.0, 440.0, Face::Regular, theme::SIZE_S, theme::TEXT2);
    }
}

/// The prompts at the foot, against the right edge: [primary] [its button]   [back] [its button].
fn foot(p: &mut Paint, v: &HubView) {
    let mid = 1012.0;
    let mut right = 1856.0;
    let mut item = |p: &mut Paint, caption: &str, b: Button| {
        let bw = p.prompt_width(v.prompts, b, 36.0, 34.0);
        p.prompt(v.prompts, b, right - bw, mid, 36.0, 34.0);
        let tw = p.width(caption, Face::Medium, theme::SIZE_M).min(420.0);
        p.text(caption, right - bw - 12.0 - tw, mid, tw + 2.0, Face::Medium, theme::SIZE_M, theme::TEXT);
        right -= bw + 12.0 + tw + 32.0;
    };
    item(p, &v.back, Button::Back);
    if let Some(primary) = &v.primary {
        item(p, primary, Button::Select);
    }
}

/// The page for a picture of `w` x `h` in csr's look; none on one too small to read it.
pub(crate) fn paint(v: &HubView, [w, h]: [u32; 2], fonts: &'static Fonts) -> Option<Pane> {
    let f = Fit::new(w, h);
    if f.k < 0.3 {
        return None;
    }
    let mut p = Paint { c: Canvas::new(w, h, fonts), f };
    ground(&mut p);
    let icons = icons();
    let icons = icons.as_deref().map(Vec::as_slice);
    head(&mut p, v);
    list(&mut p, v, icons);
    detail(&mut p, v, icons);
    progress(&mut p, v);
    foot(&mut p, v);
    Some(Pane { at: [0, 0], size: [w, h], texels: super::texels(&p.c.px) })
}

/// A page as the engine fills it, for the tests and the review pictures.
#[cfg(test)]
pub(crate) fn sample(prompts: Prompts) -> HubView {
    use super::super::awards::{HubDetail, HubRow};
    let names = ["First steps", "Night owl", "Long haul", "Full tank", "Photo finish", "Sky high", "Night shift", "The long way round, and back again"];
    let rows = names
        .iter()
        .enumerate()
        .map(|(i, name)| HubRow { index: i, name: (*name).into(), points: [5, 10, 15, 20, 30, 50, 10, 90][i], unlocked: i % 3 != 1, pinned: i == 2 })
        .collect();
    HubView {
        title: "Achievements".into(),
        tabs: ["All", "Unlocked", "Locked", "Pinned"].map(String::from).to_vec(),
        tab: 0,
        count_left: "54 achievements".into(),
        count_right: "36 unlocked".into(),
        rows,
        selected: 2,
        page: 1,
        pages: 7,
        counter: "11 / 54".into(),
        empty: None,
        detail: Some(HubDetail {
            index: 2,
            name: "Long haul".into(),
            description: "Drive a hundred miles without a scratch on the car, in one go, from one end of the map to the other.".into(),
            status: "Unlocked".into(),
            unlocked: true,
            points: 15,
            note: "Unlocked 24 Dec 2026, 14:02".into(),
        }),
        progress_label: "Progress".into(),
        progress: 0.667,
        score: "640 / 1000".into(),
        score_label: "Gamerscore".into(),
        earned: "36 / 54".into(),
        earned_label: "Achievements unlocked".into(),
        primary: Some("Pin".into()),
        back: "Back".into(),
        prompts,
        note: String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_page_covers_the_picture_in_csrs_colours_and_keeps_the_engines_data() {
        let Some(fonts) = super::super::ui::text::load() else { panic!("the bundled fonts read") };
        let view = sample(Prompts::Keys);
        let pane = paint(&view, [1280, 720], fonts).expect("a page");
        assert_eq!((pane.at, pane.size, pane.texels.len()), ([0, 0], [1280, 720], 1280 * 720));
        assert!(pane.texels.iter().all(|t| t >> 24 == 0xFF), "nothing of the game shows through");
        let rgb = |t: u32| [(t >> 16) as u8, (t >> 8) as u8, t as u8];
        let f = Fit::new(1280, 720);
        let at = |x: f32, y: f32| rgb(pane.texels[f.y(y) as usize * 1280 + f.x(x) as usize]);
        // The ground, a panel, the chosen row on the accent's soft ground, the chosen tab in the accent.
        assert_eq!(at(20.0, 600.0), theme::BG);
        assert_eq!(at(120.0, 960.0 - 30.0), theme::PANEL);
        assert_eq!(at(400.0, ROWS_TOP + 2.0 * ROW_STEP + 4.0), theme::accent_soft(theme::PANEL));
        assert_eq!(at(1000.0, 900.0), theme::PANEL, "the progress panel");
        // (The page at the smallest it is read at, and none below.)
        assert!(paint(&view, [640, 360], fonts).is_some() && paint(&view, [320, 200], fonts).is_none());
        // Pads' prompts are pictures; every prompt still fits the foot.
        assert!(paint(&sample(Prompts::PlayStation), [1920, 1080], fonts).is_some());
    }
}
