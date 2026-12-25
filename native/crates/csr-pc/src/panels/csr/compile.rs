//! The pipeline windows in csr's look (larp's compile panel, `larp-gpu` `pipeline/make.rs` `progress_panel` and `ready_panel`): the
//! window before play that compiles what is missing for this card and driver (`super::super::waiting`), and the one in play while the
//! picture waits for pipelines (`super::super::building`), drawn with the overlay's toolkit ([`super::ui`]): Inter for the words,
//! JetBrains Mono for the figures, the theme's panel, hairline and colours.
//!
//! The figures are larp's: "Compiling pipelines" with the pipelines made of those missing against the right edge, the bar filled by the
//! share of the work (each pipeline weighed by what it costs, as the engine counts it), the share in per cent and about how long is left
//! under it ("about 6 min left"), and "Shaders ready (1234 made)." when all is made. In play the window counts what was made since the
//! picture began to wait, and says whether it compiles or only loads what the driver kept.
//!
//! Both are drawn at `k` pixels a unit (the screen's DPI over 96), on the sizes their windows have: the engine's windows keep their
//! places, sizes and the places one can press in them; only what is drawn in them is csr's.

use std::time::Duration;

use csr_core::i18n;

use super::ui::canvas::Canvas;
use super::ui::text::{Face, Fonts};
use super::ui::theme::{self, Rgb};

/// A picture: width, height, straight-alpha RGBA.
pub(crate) type Picture = (u32, u32, Vec<[u8; 4]>);

/// What the window before play shows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Before {
    /// The share of the work done (all of it is one).
    pub part: f32,
    /// About how long is left, once that is known.
    pub left: Option<Duration>,
    /// All is done and the game is starting.
    pub begins: bool,
    /// Pipelines made, of those missing.
    pub made_of: Option<[u32; 2]>,
}

/// Where the pointer is in it, and what can be pressed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Pointer {
    pub over_close: bool,
    pub over_button: bool,
    /// The "Play now" button is offered (`LARP_NO_PLAY_NOW=0`).
    pub button: bool,
}

/// The places of the window before play, in units of its text's height (as `waiting` hit-tests them): its size, its margin, the button
/// and the cross.
pub(crate) struct Places {
    pub size: [f32; 2],
    pub margin: f32,
    pub button: [[f32; 2]; 2],
    pub close: [[f32; 2]; 2],
}

/// The text's height in units (`waiting`'s em at 96 DPI).
const EM: f32 = 16.0;

/// A number with a thin space between its thousands ("12 345").
fn grouped(n: u32) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push('\u{2009}');
        }
        out.push(c);
    }
    out
}

/// About how long is left, as larp says it: whole minutes from a minute on, else seconds in fives.
pub(crate) fn time_left(left: Duration) -> String {
    let secs = left.as_secs();
    if secs >= 60 {
        i18n::format("overlay.time_left_min", &[&secs.div_ceil(60)])
    } else {
        i18n::format("overlay.time_left_s", &[&(secs.div_ceil(5) * 5).max(5)])
    }
}

/// The count against the title's right edge: made of missing.
pub(crate) fn count(made_of: Option<[u32; 2]>) -> Option<String> {
    made_of.map(|[made, of]| format!("{} / {}", grouped(made.min(of)), grouped(of)))
}

struct Draw<'a> {
    c: Canvas,
    k: f32,
    _fonts: &'a Fonts,
}

impl Draw<'_> {
    fn s(&self, v: f32) -> f32 {
        v * self.k
    }

    #[allow(clippy::too_many_arguments)]
    fn text(&mut self, text: &str, x: f32, mid: f32, room: f32, face: Face, size: f32, col: Rgb) -> f32 {
        let px = self.s(size);
        let text = self.c.fitted(text, face, px, self.s(room));
        self.c.text_mid(self.s(x), self.s(mid), face, px, col, 1.0, &text) / self.k
    }

    #[allow(clippy::too_many_arguments)]
    fn text_right(&mut self, text: &str, right: f32, mid: f32, room: f32, face: Face, size: f32, col: Rgb) -> f32 {
        let w = (self.c.width(face, self.s(size), text) / self.k).min(room);
        self.text(text, right - w, mid, room, face, size, col);
        w
    }

    /// Wrapped into at most `lines` lines from the baseline `first`.
    #[allow(clippy::too_many_arguments)]
    fn wrapped(&mut self, text: &str, x: f32, first: f32, room: f32, step: f32, lines: usize, face: Face, size: f32, col: Rgb) {
        let px = self.s(size);
        let all = self.c.wrap(text, face, px, self.s(room));
        for (i, line) in all.iter().take(lines).enumerate() {
            let line = if i + 1 == lines && all.len() > lines { self.c.fitted(&format!("{line}…"), face, px, self.s(room)) } else { line.clone() };
            self.c.text(self.s(x), self.s(first + i as f32 * step), face, px, 0.0, col, 1.0, &line);
        }
    }

    fn round(&mut self, (x, y, w, h): (f32, f32, f32, f32), radius: f32, col: Rgb, a: f32) {
        let r = (self.s(x), self.s(y), self.s(x + w), self.s(y + h));
        self.c.round(r, self.s(radius), col, a);
    }

    /// The window's card: the panel over all of it, its hairline.
    fn card(&mut self, radius: f32) {
        let (w, h) = (self.c.w as f32, self.c.h as f32);
        let r = self.s(radius);
        self.c.round((0.0, 0.0, w, h), r, theme::PANEL, 1.0);
        self.c.outline((0.0, 0.0, w, h), r, self.s(1.0).max(1.0), [255, 255, 255], theme::LINE_STRONG);
    }

    /// The bar: a track, the share done in the data colour.
    fn bar(&mut self, (x, y, w, h): (f32, f32, f32, f32), part: f32) {
        self.round((x, y, w, h), h / 2.0, theme::RAISED, 1.0);
        if part > 0.0 {
            self.round((x, y, (w * part.clamp(0.0, 1.0)).max(h), h), h / 2.0, theme::DATA, 1.0);
        }
    }
}

/// The window before play, `size` pixels, at `k` pixels a unit; `places` in its text's height.
pub(crate) fn before_play(now: &Before, pointer: Pointer, places: &Places, size: [u32; 2], k: f32, fonts: &'static Fonts) -> Picture {
    let mut d = Draw { c: Canvas::new(size[0], size[1], fonts), k, _fonts: fonts };
    let u = |em: f32| em * EM;
    let (left, room) = (u(places.margin), u(places.size[0] - 2.0 * places.margin));
    let right = left + room;
    d.card(theme::PANEL_R);
    d.text("csr", left, 28.0, 120.0, Face::Brand, theme::SIZE_S, theme::ACCENT);
    // The cross: a soft ground under the pointer.
    let [[cx, cy], [cw, ch]] = places.close;
    let (mx, my) = (u(cx + cw / 2.0), u(cy + ch / 2.0));
    if pointer.over_close {
        d.c.disc(d.s(mx), d.s(my), d.s(15.0), theme::HOVER, 1.0);
    }
    let ink = if pointer.over_close { theme::TEXT } else { theme::TEXT2 };
    let (a, t) = (d.s(5.5), d.s(1.6).max(1.2));
    d.c.line((d.s(mx) - a, d.s(my) - a), (d.s(mx) + a, d.s(my) + a), t, ink, 1.0);
    d.c.line((d.s(mx) - a, d.s(my) + a), (d.s(mx) + a, d.s(my) - a), t, ink, 1.0);
    // The title, the count against its right edge, why it is done.
    let count = count(now.made_of);
    let count_w = count.as_deref().map_or(0.0, |c| d.text_right(c, right, 74.0, 200.0, Face::Mono, theme::SIZE_S, theme::TEXT2));
    d.text(i18n::text("overlay.compiling_pipelines"), left, 74.0, room - count_w - 16.0, Face::Semibold, theme::SIZE_L, theme::TEXT);
    let why = "This happens at the first start and after a new graphics driver. It keeps the game from stuttering while you play.";
    d.wrapped(why, left, 108.0, room, 21.0, 2, Face::Regular, theme::SIZE_S, theme::TEXT2);
    // The bar and the figures under it.
    let part = if now.begins { 1.0 } else { now.part };
    d.bar((left, 146.0, room, 8.0), part);
    if now.begins {
        let ready = match now.made_of {
            Some([made, _]) => i18n::format("overlay.pipelines_ready", &[&grouped(made)]),
            None => String::new(),
        };
        let w = if ready.is_empty() { 0.0 } else { d.text(&ready, left, 178.0, room, Face::Medium, theme::SIZE_S, theme::SUCCESS) + 12.0 };
        d.text("The game is starting\u{2026}", left + w, 178.0, room - w, Face::Semibold, theme::SIZE_S, theme::TEXT);
        return (d.c.w, d.c.h, d.c.px);
    }
    d.text(&format!("{} %", (part * 100.0) as u32), left, 178.0, 120.0, Face::MonoMedium, theme::SIZE_S, theme::TEXT);
    let (said, col) = match now.left {
        Some(l) => (time_left(l), theme::TEXT2),
        None => ("working out how long it takes".to_owned(), theme::TEXT3),
    };
    d.text_right(&said, right, 178.0, room - 80.0, Face::Regular, theme::SIZE_S, col);
    let [[bx, by], [bw, bh]] = places.button;
    if !pointer.button {
        let then = "The game starts by itself when every shader is made, so nothing stutters while you play.";
        d.wrapped(then, left, u(by) + 14.0, room, 19.0, 2, Face::Regular, theme::SIZE_XS, theme::TEXT3);
        return (d.c.w, d.c.h, d.c.px);
    }
    let b = (u(bx), u(by), u(bw), u(bh));
    let (ground, ink) = if pointer.over_button { (theme::ACCENT, theme::ON_ACCENT) } else { (theme::RAISED, theme::TEXT) };
    d.round(b, b.3 / 2.0, ground, 1.0);
    let label = "Play now";
    let lw = d.c.width(Face::Semibold, d.s(theme::SIZE_S), label) / d.k;
    d.text(label, b.0 + (b.2 - lw) / 2.0, b.1 + b.3 / 2.0, b.2, Face::Semibold, theme::SIZE_S, ink);
    let then = "The game may stutter where it is new to you. The rest is prepared at the next start.";
    let tx = b.0 + b.2 + 18.0;
    d.wrapped(then, tx, b.1 + 15.0, right - tx, 18.0, 2, Face::Regular, theme::SIZE_XS, theme::TEXT2);
    (d.c.w, d.c.h, d.c.px)
}

/// The window in play: whether it compiles (else it only loads what the driver kept), and how many were made since the picture began
/// to wait; `size` pixels at `k` pixels a unit.
pub(crate) fn in_play(builds: bool, done: u64, size: [u32; 2], k: f32, fonts: &'static Fonts) -> Picture {
    let mut d = Draw { c: Canvas::new(size[0], size[1], fonts), k, _fonts: fonts };
    let w = size[0] as f32 / k;
    let (left, right) = (26.0, w - 22.0);
    d.card(theme::INSET_R + 4.0);
    d.round((10.0, 18.0, 4.0, size[1] as f32 / k - 36.0), 2.0, theme::DATA, 1.0);
    let done = i18n::format("building.done", &[&grouped(u32::try_from(done).unwrap_or(u32::MAX))]);
    let count_w = d.text_right(&done, right, 31.0, 160.0, Face::Mono, theme::SIZE_S, theme::TEXT2);
    let title = i18n::text(if builds { "overlay.compiling_pipelines" } else { "overlay.loading_pipelines" });
    d.text(title, left, 31.0, right - left - count_w - 14.0, Face::Semibold, theme::SIZE_M, theme::TEXT);
    d.wrapped(i18n::text("building.why"), left, 66.0, right - left, 19.0, 2, Face::Regular, theme::SIZE_S - 1.0, theme::TEXT2);
    (d.c.w, d.c.h, d.c.px)
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(crate) fn places() -> Places {
        Places { size: [36.0, 16.4], margin: 2.2, button: [[2.2, 12.2], [8.6, 2.5]], close: [[32.6, 0.6], [2.8, 2.2]] }
    }

    #[test]
    fn the_figures_are_larps() {
        assert_eq!(count(Some([1234, 56_789])).as_deref(), Some("1\u{2009}234 / 56\u{2009}789"));
        assert_eq!(count(Some([70, 60])).as_deref(), Some("60 / 60"));
        assert_eq!(count(None), None);
        assert_eq!(grouped(999), "999");
        let [min, s] = [time_left(Duration::from_secs(341)), time_left(Duration::from_secs(12))];
        assert!(min.contains('6') && s.contains("15"), "{min} | {s}");
    }

    #[test]
    fn the_windows_are_drawn_on_their_sizes_in_csrs_panel() {
        let fonts = super::super::ui::text::load().expect("the bundled fonts read");
        let before = Before { part: 0.43, left: Some(Duration::from_secs(341)), begins: false, made_of: Some([1234, 2870]) };
        for (k, pointer) in [(1.0, Pointer::default()), (1.5, Pointer { over_button: true, button: true, over_close: true })] {
            let size = [(36.0 * EM * k).ceil() as u32, (16.4 * EM * k).ceil() as u32];
            let (w, h, px) = before_play(&before, pointer, &places(), size, k, fonts);
            assert_eq!((w, h, px.len()), (size[0], size[1], (size[0] * size[1]) as usize));
            // Its corners are round (nothing there), its middle the panel's.
            assert_eq!(px[0][3], 0);
            let at = |x: f32, y: f32| px[(y * k) as usize * w as usize + (x * k) as usize];
            assert_eq!(at(300.0, 163.0), [theme::PANEL[0], theme::PANEL[1], theme::PANEL[2], 255]);
            // The bar's done part is in the data colour, the rest is the track.
            let [r, g, b, _] = at(36.0 + 10.0, 150.0);
            assert_eq!([r, g, b], theme::DATA);
            let [r, g, b, _] = at(36.0 + 0.9 * 504.0, 150.0);
            assert_eq!([r, g, b], theme::RAISED);
        }
        let (w, h, px) = in_play(true, 312, [480, 119], 1.0, fonts);
        assert_eq!((w, h, px.len()), (480, 119, 480 * 119));
        assert_eq!(px[60 * 480 + 2][..3], theme::PANEL);
    }
}
