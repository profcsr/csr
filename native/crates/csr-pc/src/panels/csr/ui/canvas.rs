//! A picture drawn on the processor: anti-aliased shapes (rounded rectangles, their outlines,
//! soft shadows, discs, lines) by their signed distance at each pixel's middle, and text from
//! [`super::text`]. The pixels are sRGB with straight alpha, laid over one another with the
//! usual "over"; where what lies under is solid (nearly everywhere inside a panel) that is one
//! mix a channel. A shape is worked out only where its edge is: its inside is filled row by row.

use super::text::{Face, Fonts};
use super::theme::Rgb;

/// A rectangle: left, top, right, bottom.
pub type Rect = (f32, f32, f32, f32);

pub struct Canvas {
    pub w: u32,
    pub h: u32,
    /// Rows top to bottom, straight alpha.
    pub px: Vec<[u8; 4]>,
    pub fonts: &'static Fonts,
    /// Nothing is drawn outside this (whole pixels: left, top, right, bottom).
    clip: (i32, i32, i32, i32),
}

/// `c` laid over `p` at `a`.
#[inline]
fn over(p: &mut [u8; 4], c: Rgb, a: f32) {
    if a <= 0.0 {
        return;
    }
    let a = a.min(1.0);
    match p[3] {
        255 => {
            for i in 0..3 {
                let d = f32::from(p[i]);
                p[i] = (d + (f32::from(c[i]) - d) * a + 0.5) as u8;
            }
        }
        0 => {
            *p = [c[0], c[1], c[2], (a * 255.0 + 0.5) as u8];
        }
        da => {
            let da = f32::from(da) / 255.0;
            let oa = a + da * (1.0 - a);
            for i in 0..3 {
                p[i] = ((f32::from(c[i]) * a + f32::from(p[i]) * da * (1.0 - a)) / oa + 0.5).min(255.0) as u8;
            }
            p[3] = (oa * 255.0 + 0.5) as u8;
        }
    }
}

/// The signed distance from `(x, y)` to a rectangle's edge (negative inside), its corners
/// rounded by `r`.
#[inline]
fn round_distance(x: f32, y: f32, (x0, y0, x1, y1): Rect, r: f32) -> f32 {
    let (cx, cy, hx, hy) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0, (x1 - x0) / 2.0, (y1 - y0) / 2.0);
    let qx = (x - cx).abs() - (hx - r);
    let qy = (y - cy).abs() - (hy - r);
    let (ox, oy) = (qx.max(0.0), qy.max(0.0));
    (ox * ox + oy * oy).sqrt() + qx.max(qy).min(0.0) - r
}

/// The columns of row `y` (within `rx0..rx1`) surely inside `r` rounded by `radius`: none in a
/// row its edge crosses; else in from the sides by what the corner's curve takes at this
/// height, and a pixel more.
fn solid_span((x0, y0, x1, y1): Rect, radius: f32, y: i32, rx0: i32, rx1: i32) -> (i32, i32) {
    let cy = y as f32 + 0.5;
    if cy - 0.5 < y0 || cy + 0.5 > y1 {
        return (rx1, rx1);
    }
    let dy = (y0 + radius - (cy - 0.5)).max((cy + 0.5) - (y1 - radius)).max(0.0);
    let inset = if dy > 0.0 { radius - (radius * radius - dy.min(radius).powi(2)).sqrt() } else { 0.0 };
    let (s0, s1) = (((x0 + inset).ceil() as i32 + 1).max(rx0), ((x1 - inset).floor() as i32 - 1).min(rx1));
    if s0 < s1 { (s0, s1) } else { (rx1, rx1) }
}

#[inline]
fn cover(d: f32) -> f32 {
    (0.5 - d).clamp(0.0, 1.0)
}

impl Canvas {
    /// A clear picture `w` x `h`.
    pub fn new(w: u32, h: u32, fonts: &'static Fonts) -> Canvas {
        Canvas { w, h, px: vec![[0; 4]; (w * h) as usize], fonts, clip: (0, 0, w as i32, h as i32) }
    }

    /// Draws only inside `r` from here on (none: the whole picture).
    pub fn clip(&mut self, r: Option<Rect>) {
        self.clip = match r {
            Some((x0, y0, x1, y1)) => (
                (x0.floor() as i32).max(0),
                (y0.floor() as i32).max(0),
                (x1.ceil() as i32).min(self.w as i32),
                (y1.ceil() as i32).min(self.h as i32),
            ),
            None => (0, 0, self.w as i32, self.h as i32),
        };
    }

    #[inline]
    fn put(&mut self, x: i32, y: i32, c: Rgb, a: f32) {
        let (cx0, cy0, cx1, cy1) = self.clip;
        if x < cx0 || y < cy0 || x >= cx1 || y >= cy1 {
            return;
        }
        over(&mut self.px[(y as u32 * self.w + x as u32) as usize], c, a);
    }

    /// `c` laid over pixel `(x, y)` at `a` (inside the clip).
    pub fn blend_at(&mut self, x: i32, y: i32, c: Rgb, a: f32) {
        self.put(x, y, c, a);
    }

    /// The rows and columns of whole pixels `r` reaches (with one more for its fringe), clipped.
    fn reach(&self, (x0, y0, x1, y1): Rect, more: f32) -> (i32, i32, i32, i32) {
        let (cx0, cy0, cx1, cy1) = self.clip;
        (
            ((x0 - more).floor() as i32).max(cx0),
            ((y0 - more).floor() as i32).max(cy0),
            ((x1 + more).ceil() as i32).min(cx1),
            ((y1 + more).ceil() as i32).min(cy1),
        )
    }

    /// The whole picture filled with `c` at `a` (alpha set, not laid over).
    pub fn fill(&mut self, c: Rgb, a: f32) {
        let a = (a.clamp(0.0, 1.0) * 255.0).round() as u8;
        self.px.fill([c[0], c[1], c[2], a]);
    }

    /// A rectangle, its edges anti-aliased.
    pub fn rect(&mut self, r: Rect, c: Rgb, a: f32) {
        self.round(r, 0.0, c, a);
    }

    /// A rectangle with its corners rounded by `radius` (at most half its shorter side).
    pub fn round(&mut self, r: Rect, radius: f32, c: Rgb, a: f32) {
        let (x0, y0, x1, y1) = r;
        if x1 <= x0 || y1 <= y0 || a <= 0.0 {
            return;
        }
        let radius = radius.clamp(0.0, (x1 - x0).min(y1 - y0) / 2.0);
        let (rx0, ry0, rx1, ry1) = self.reach(r, 1.0);
        for y in ry0..ry1 {
            let cy = y as f32 + 0.5;
            let (sx0, sx1) = solid_span(r, radius, y, rx0, rx1);
            let row = (y as u32 * self.w) as usize;
            for x in (rx0..sx0.min(rx1)).chain(sx1.max(rx0)..rx1) {
                let d = round_distance(x as f32 + 0.5, cy, r, radius);
                over(&mut self.px[row + x as usize], c, a * cover(d));
            }
            if sx0 < sx1 {
                self.run(row, sx0, sx1, c, a);
            }
        }
    }

    /// `c` at `a` over the pixels `x0..x1` of the row starting at `row`: a run of like pixels
    /// (a panel's inside) is worked out once.
    fn run(&mut self, row: usize, x0: i32, x1: i32, c: Rgb, a: f32) {
        let mut memo: Option<([u8; 4], [u8; 4])> = None;
        for p in &mut self.px[row + x0 as usize..row + x1 as usize] {
            match memo {
                Some((was, now)) if *p == was => *p = now,
                _ => {
                    let was = *p;
                    over(p, c, a);
                    memo = Some((was, *p));
                }
            }
        }
    }

    /// [`Canvas::round`] in a gradient between its corners' colours (top left, top right,
    /// bottom left, bottom right).
    pub fn round_gradient(&mut self, r: Rect, radius: f32, corners: [Rgb; 4], a: f32) {
        let (x0, y0, x1, y1) = r;
        if x1 <= x0 || y1 <= y0 || a <= 0.0 {
            return;
        }
        let radius = radius.clamp(0.0, (x1 - x0).min(y1 - y0) / 2.0);
        let (rx0, ry0, rx1, ry1) = self.reach(r, 1.0);
        let lerp = |p: Rgb, q: Rgb, t: f32| -> [f32; 3] { std::array::from_fn(|i| f32::from(p[i]) + (f32::from(q[i]) - f32::from(p[i])) * t) };
        for y in ry0..ry1 {
            let fy = ((y as f32 + 0.5 - y0) / (y1 - y0)).clamp(0.0, 1.0);
            let (l, rr) = (lerp(corners[0], corners[2], fy), lerp(corners[1], corners[3], fy));
            for x in rx0..rx1 {
                let fx = ((x as f32 + 0.5 - x0) / (x1 - x0)).clamp(0.0, 1.0);
                let colour: Rgb = std::array::from_fn(|i| (l[i] + (rr[i] - l[i]) * fx).round().clamp(0.0, 255.0) as u8);
                let k = cover(round_distance(x as f32 + 0.5, y as f32 + 0.5, r, radius));
                if k > 0.0 {
                    let i = (y as u32 * self.w + x as u32) as usize;
                    over(&mut self.px[i], colour, a * k);
                }
            }
        }
    }

    /// The outline of a rounded rectangle, `t` thick, inside its edge.
    pub fn outline(&mut self, r: Rect, radius: f32, t: f32, c: Rgb, a: f32) {
        let (x0, y0, x1, y1) = r;
        if x1 <= x0 || y1 <= y0 || a <= 0.0 {
            return;
        }
        let radius = radius.clamp(0.0, (x1 - x0).min(y1 - y0) / 2.0);
        let inner = (x0 + t, y0 + t, x1 - t, y1 - t);
        let inner_r = (radius - t).max(0.0);
        let (rx0, ry0, rx1, ry1) = self.reach(r, 1.0);
        let band = t + radius + 2.0;
        for y in ry0..ry1 {
            let cy = y as f32 + 0.5;
            let full = cy < y0 + band || cy > y1 - band;
            let row = (y as u32 * self.w) as usize;
            let mut x = rx0;
            while x < rx1 {
                // In a middle row only the two sides' strips.
                if !full && x as f32 > x0 + t + 2.0 && (x as f32) < x1 - t - 3.0 {
                    x = ((x1 - t - 3.0).ceil() as i32).max(x + 1);
                    continue;
                }
                let cx = x as f32 + 0.5;
                let outer = cover(round_distance(cx, cy, r, radius));
                let inside = if inner.2 > inner.0 && inner.3 > inner.1 { cover(round_distance(cx, cy, inner, inner_r)) } else { 0.0 };
                over(&mut self.px[row + x as usize], c, a * (outer - inside).max(0.0));
                x += 1;
            }
        }
    }

    /// A soft shadow under a rounded rectangle: `c` at `a` under it, fading out over `blur`
    /// past its edge, the whole moved down by `dy`.
    pub fn shadow(&mut self, r: Rect, radius: f32, blur: f32, dy: f32, c: Rgb, a: f32) {
        let r = (r.0, r.1 + dy, r.2, r.3 + dy);
        let (rx0, ry0, rx1, ry1) = self.reach(r, blur + 1.0);
        let radius = radius.clamp(0.0, (r.2 - r.0).min(r.3 - r.1) / 2.0);
        for y in ry0..ry1 {
            let cy = y as f32 + 0.5;
            let row = (y as u32 * self.w) as usize;
            let (sx0, sx1) = solid_span(r, radius, y, rx0, rx1);
            for x in (rx0..sx0.min(rx1)).chain(sx1.max(rx0)..rx1) {
                let d = round_distance(x as f32 + 0.5, cy, r, radius);
                let f = if d <= 0.0 { 1.0 } else { (1.0 - d / blur).max(0.0) };
                if f > 0.0 {
                    over(&mut self.px[row + x as usize], c, a * f * f);
                }
            }
            if sx0 < sx1 {
                self.run(row, sx0, sx1, c, a);
            }
        }
    }

    /// A shape by its signed distance over its box, anti-aliased.
    fn shape(&mut self, b: Rect, c: Rgb, a: f32, d: impl Fn(f32, f32) -> f32) {
        let (rx0, ry0, rx1, ry1) = self.reach(b, 1.0);
        for y in ry0..ry1 {
            for x in rx0..rx1 {
                let k = cover(d(x as f32 + 0.5, y as f32 + 0.5));
                if k > 0.0 {
                    self.put(x, y, c, a * k);
                }
            }
        }
    }

    /// A disc.
    pub fn disc(&mut self, cx: f32, cy: f32, r: f32, c: Rgb, a: f32) {
        self.shape((cx - r, cy - r, cx + r, cy + r), c, a, |x, y| ((x - cx).powi(2) + (y - cy).powi(2)).sqrt() - r);
    }

    /// A circle's line, `t` thick, its middle on the circle of `r`.
    pub fn ring(&mut self, cx: f32, cy: f32, r: f32, t: f32, c: Rgb, a: f32) {
        let o = r + t;
        self.shape((cx - o, cy - o, cx + o, cy + o), c, a, |x, y| (((x - cx).powi(2) + (y - cy).powi(2)).sqrt() - r).abs() - t / 2.0);
    }

    /// A line from `p` to `q`, `t` thick, its ends round.
    pub fn line(&mut self, (ax, ay): (f32, f32), (bx, by): (f32, f32), t: f32, c: Rgb, a: f32) {
        let (dx, dy) = (bx - ax, by - ay);
        let len2 = (dx * dx + dy * dy).max(1e-6);
        let r = t / 2.0;
        let b = (ax.min(bx) - r, ay.min(by) - r, ax.max(bx) + r, ay.max(by) + r);
        self.shape(b, c, a, |x, y| {
            let s = (((x - ax) * dx + (y - ay) * dy) / len2).clamp(0.0, 1.0);
            ((x - ax - s * dx).powi(2) + (y - ay - s * dy).powi(2)).sqrt() - r
        });
    }

    /// A chevron pointing right (or left), its middle at `(x, y)`, `h` high.
    pub fn chevron(&mut self, x: f32, y: f32, h: f32, right: bool, c: Rgb, a: f32) {
        let w = h * 0.5 * if right { 1.0 } else { -1.0 };
        let t = (h * 0.16).max(1.25);
        self.line((x - w / 2.0, y - h / 2.0), (x + w / 2.0, y), t, c, a);
        self.line((x + w / 2.0, y), (x - w / 2.0, y + h / 2.0), t, c, a);
    }

    /// `text` in `face` at `px`, its baseline at `baseline`, from `x` (`track` more after each
    /// character); returns how wide it is.
    #[allow(clippy::too_many_arguments)]
    pub fn text(&mut self, x: f32, baseline: f32, face: Face, px: f32, track: f32, c: Rgb, a: f32, text: &str) -> f32 {
        let fonts = self.fonts;
        let mut pen = x;
        let base = baseline.round() as i32;
        let space = fonts.advance(face, px, ' ');
        for ch in text.chars() {
            if ch == ' ' {
                pen += space + track;
                continue;
            }
            let Some(g) = fonts.glyph(face, px, ch) else { continue };
            let gx = pen.round() as i32 + g.left;
            let gy = base - g.top;
            let (cx0, cy0, cx1, cy1) = self.clip;
            for yy in 0..g.h as i32 {
                let y = gy + yy;
                if y < cy0 || y >= cy1 {
                    continue;
                }
                let row = (y as u32 * self.w) as usize;
                let from = (yy as u32 * g.w) as usize;
                for xx in 0..g.w as i32 {
                    let x = gx + xx;
                    let k = g.cover[from + xx as usize];
                    if k == 0 || x < cx0 || x >= cx1 {
                        continue;
                    }
                    over(&mut self.px[row + x as usize], c, a * f32::from(k) / 255.0);
                }
            }
            pen += g.advance + track;
        }
        (pen - x - track).max(0.0)
    }

    /// The baseline that sets `face`'s capitals at `px` on the middle `mid`.
    pub fn baseline(&self, mid: f32, face: Face, px: f32) -> f32 {
        mid + self.fonts.cap(face, px) / 2.0
    }

    /// [`Canvas::text`] with its capitals' middle at `mid`.
    #[allow(clippy::too_many_arguments)]
    pub fn text_mid(&mut self, x: f32, mid: f32, face: Face, px: f32, c: Rgb, a: f32, text: &str) -> f32 {
        let base = self.baseline(mid, face, px);
        self.text(x, base, face, px, 0.0, c, a, text)
    }

    /// [`Canvas::text_mid`] ending at `right`; returns where it begins.
    #[allow(clippy::too_many_arguments)]
    pub fn text_right(&mut self, right: f32, mid: f32, face: Face, px: f32, c: Rgb, a: f32, text: &str) -> f32 {
        let w = self.width(face, px, text);
        self.text_mid(right - w, mid, face, px, c, a, text);
        right - w
    }

    /// A square picture (`side` x `side`, straight-alpha BGRA, as the achievements' pictures and the pad's buttons are kept) laid over
    /// the square at `(x0, y0)` `size` wide, sampled bilinear, its corners rounded by `radius`; `dim` greys it (a locked one). The
    /// engine's page's own `image`, on this canvas.
    pub fn image(&mut self, bgra: &[u8], side: u32, (x0, y0, size): (f32, f32, f32), radius: f32, dim: bool) {
        if side == 0 || bgra.len() < (side * side * 4) as usize || size < 1.0 {
            return;
        }
        let (rx0, ry0, rx1, ry1) = self.reach((x0, y0, x0 + size, y0 + size), 0.0);
        let scale = side as f32 / size;
        let rect = (x0, y0, x0 + size, y0 + size);
        let radius = radius.clamp(0.0, size / 2.0);
        for y in ry0..ry1 {
            for x in rx0..rx1 {
                let (cx, cy) = (x as f32 + 0.5 - x0, y as f32 + 0.5 - y0);
                if cx < 0.0 || cy < 0.0 || cx >= size || cy >= size {
                    continue;
                }
                let edge = if radius <= 0.0 { 1.0 } else { cover(round_distance(x as f32 + 0.5, y as f32 + 0.5, rect, radius)) };
                let (u, v) = ((cx * scale - 0.5).max(0.0), (cy * scale - 0.5).max(0.0));
                let (u0, v0) = ((u as u32).min(side - 1), (v as u32).min(side - 1));
                let (u1, v1) = ((u0 + 1).min(side - 1), (v0 + 1).min(side - 1));
                let (fu, fv) = (u - u0 as f32, v - v0 as f32);
                let at = |uu: u32, vv: u32, k: usize| f32::from(bgra[((vv * side + uu) * 4) as usize + k]);
                let mut c = [0f32; 4];
                for (k, ck) in c.iter_mut().enumerate() {
                    let top = at(u0, v0, k) * (1.0 - fu) + at(u1, v0, k) * fu;
                    let low = at(u0, v1, k) * (1.0 - fu) + at(u1, v1, k) * fu;
                    *ck = top * (1.0 - fv) + low * fv;
                }
                let (mut b, mut g, mut r) = (c[0], c[1], c[2]);
                if dim {
                    let grey = (0.299 * r + 0.587 * g + 0.114 * b) * 0.55;
                    (r, g, b) = (grey, grey, grey);
                }
                let rgb = [r, g, b].map(|v| v.round().clamp(0.0, 255.0) as u8);
                self.put(x, y, rgb, c[3] / 255.0 * edge);
            }
        }
    }

    /// The whole picture made of `bgr` (`w` x `h` BGR, as the page's background is kept), opaque.
    pub fn fill_bgr(&mut self, bgr: &[u8]) {
        if bgr.len() != self.px.len() * 3 {
            return;
        }
        for (p, s) in self.px.iter_mut().zip(bgr.chunks_exact(3)) {
            *p = [s[2], s[1], s[0], 255];
        }
    }

    /// How wide `text` is.
    pub fn width(&self, face: Face, px: f32, text: &str) -> f32 {
        self.fonts.width(face, px, 0.0, text)
    }

    /// `text` cut with "…" to fit `room`.
    pub fn fitted(&self, text: &str, face: Face, px: f32, room: f32) -> String {
        fitted(self.fonts, text, face, px, room)
    }

    /// `text` broken into lines no wider than `room` (at its spaces; between any two
    /// characters of a text in Chinese, Japanese or Korean).
    pub fn wrap(&self, text: &str, face: Face, px: f32, room: f32) -> Vec<String> {
        wrap(self.fonts, text, face, px, room)
    }
}

/// `text` cut with "…" to fit `room` in `face` at `px`.
pub fn fitted(fonts: &Fonts, text: &str, face: Face, px: f32, room: f32) -> String {
    if fonts.width(face, px, 0.0, text) <= room {
        return text.to_owned();
    }
    let chars: Vec<char> = text.chars().collect();
    let ellipsis = fonts.width(face, px, 0.0, "…");
    let mut w = 0.0;
    let mut n = 0;
    for &c in &chars {
        let next = w + fonts.advance(face, px, c);
        if next + ellipsis > room {
            break;
        }
        w = next;
        n += 1;
    }
    if n == 0 {
        return String::new();
    }
    chars[..n].iter().collect::<String>().trim_end().to_owned() + "…"
}

/// `text` broken into lines no wider than `room` in `face` at `px`.
pub fn wrap(fonts: &Fonts, text: &str, face: Face, px: f32, room: f32) -> Vec<String> {
    let mut lines = Vec::new();
    for paragraph in text.split('\n') {
        let mut line = String::new();
        let cjk = paragraph.chars().any(|c| csr_core::i18n::char_width(c) > 1);
        let pieces: Vec<String> =
            if cjk { paragraph.chars().map(String::from).collect() } else { paragraph.split_whitespace().map(|w| format!("{w} ")).collect() };
        for p in pieces {
            let next = format!("{line}{p}");
            if !line.is_empty() && fonts.width(face, px, 0.0, next.trim_end()) > room {
                lines.push(line.trim_end().to_owned());
                line = p;
            } else {
                line = next;
            }
            // A word longer than the line: cut.
            if fonts.width(face, px, 0.0, line.trim_end()) > room {
                lines.push(fitted(fonts, line.trim_end(), face, px, room));
                line.clear();
            }
        }
        if !line.trim().is_empty() {
            lines.push(line.trim_end().to_owned());
        }
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::super::theme;
    use super::*;

    fn canvas(w: u32, h: u32) -> Canvas {
        Canvas::new(w, h, super::super::text::load().expect("fonts"))
    }

    #[test]
    fn a_rounded_rectangle_is_solid_inside_clear_outside_and_soft_at_its_corners() {
        let mut c = canvas(64, 48);
        c.round((8.0, 8.0, 56.0, 40.0), 12.0, theme::PANEL, 1.0);
        let at = |x: u32, y: u32| c.px[(y * 64 + x) as usize];
        assert_eq!(at(32, 24), [0x16, 0x18, 0x1e, 255]);
        assert_eq!(at(32, 8), [0x16, 0x18, 0x1e, 255], "the top edge's row is whole");
        assert_eq!(at(2, 2)[3], 0);
        assert_eq!(at(8, 8)[3], 0, "the corner itself is cut away");
        // Along the curve the edge pixels are partly covered.
        assert!((8..20).any(|x| (8..20).any(|y| (1..255).contains(&at(x, y)[3]))));
        // Solid fill and the distance agree everywhere.
        for y in 0..48 {
            for x in 0..64 {
                let d = round_distance(x as f32 + 0.5, y as f32 + 0.5, (8.0, 8.0, 56.0, 40.0), 12.0);
                let want = (cover(d) * 255.0).round() as i32;
                assert!((i32::from(at(x, y)[3]) - want).abs() <= 1, "{x},{y}: {} vs {want}", at(x, y)[3]);
            }
        }
    }

    #[test]
    fn an_outline_leaves_the_inside_as_it_was() {
        let mut c = canvas(64, 48);
        c.round((0.0, 0.0, 64.0, 48.0), 10.0, theme::PANEL, 1.0);
        c.outline((4.0, 4.0, 60.0, 44.0), 8.0, 2.0, theme::ACCENT, 1.0);
        assert_eq!(c.px[24 * 64 + 32], [0x16, 0x18, 0x1e, 255]);
        assert_eq!(c.px[24 * 64 + 4], [theme::ACCENT[0], theme::ACCENT[1], theme::ACCENT[2], 255]);
        assert_eq!(c.px[24 * 64 + 7], [0x16, 0x18, 0x1e, 255]);
    }

    #[test]
    fn text_is_drawn_inside_its_width_and_fitted_text_fits() {
        let mut c = canvas(200, 40);
        c.fill(theme::PANEL, 1.0);
        let w = c.text_mid(10.0, 20.0, Face::Regular, 15.0, theme::TEXT, 1.0, "Frame time");
        assert!(w > 50.0 && w < 90.0, "{w}");
        let inked: Vec<u32> = (0..200u32).filter(|&x| (0..40).any(|y| c.px[(y * 200 + x) as usize] != [0x16, 0x18, 0x1e, 255])).collect();
        assert!(*inked.first().unwrap() >= 10 && *inked.last().unwrap() as f32 <= 10.0 + w + 1.0, "{inked:?}");
        let f = c.fitted("A long label that cannot fit", Face::Regular, 15.0, 80.0);
        assert!(f.ends_with('…') && c.width(Face::Regular, 15.0, &f) <= 80.0, "{f}");
        let lines = c.wrap("some help text that wraps over a few lines", Face::Regular, 15.0, 90.0);
        assert!(lines.len() >= 3 && lines.iter().all(|l| c.width(Face::Regular, 15.0, l) <= 90.0), "{lines:?}");
    }
}
