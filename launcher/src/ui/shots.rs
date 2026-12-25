//! Review screenshots, for developers only: `--shot <file.png>` renders the
//! window's content off screen (no window, no GPU: egui's meshes are drawn
//! by a small software rasterizer here), saves it (and, for a page taller
//! than the window, each further screenful as `<file>-2.png`, `-3`, ...) and
//! exits. `--scale <f>` renders as on a display scaled by `f` (125 % =
//! 1.25): the same size in points with `f` times the pixels.
//!
//! Nothing here runs unless a flag asks for it.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use eframe::egui::{self, Color32, Pos2, Rect, TextureId};

/// Frames laid out before a screenshot: fonts load, switches settle.
pub const SETTLE_FRAMES: u32 = 30;
/// Screenfuls saved at most.
pub const MAX_PARTS: u32 = 8;

/// The developer flags that shape the window before it opens.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Flags {
    pub shot: Option<PathBuf>,
    pub scale: Option<f32>,
    /// `--size <w>x<h>`: the window's size in points (the launcher's
    /// smallest is 860 x 560); none: 1080 x 760.
    pub size: Option<(f32, f32)>,
}

impl Flags {
    pub fn parse(args: &[String]) -> Self {
        let mut f = Flags::default();
        for pair in args.windows(2) {
            match pair[0].as_str() {
                "--shot" => f.shot = Some(PathBuf::from(&pair[1])),
                "--scale" => {
                    f.scale = pair[1]
                        .parse::<f32>()
                        .ok()
                        .filter(|s| (0.5..=4.0).contains(s));
                }
                "--size" => {
                    f.size = pair[1]
                        .split_once('x')
                        .and_then(|(w, h)| Some((w.parse::<f32>().ok()?, h.parse::<f32>().ok()?)))
                        .filter(|(w, h)| {
                            (320.0..=7680.0).contains(w) && (240.0..=4320.0).contains(h)
                        });
                }
                _ => {}
            }
        }
        f
    }
}

/// What the page reported about its scroll area this frame.
#[derive(Clone, Copy, Debug, Default)]
pub struct PageSize {
    pub content: f32,
    pub view: f32,
}

/// A texture as the rasterizer keeps it.
struct Texture {
    size: [usize; 2],
    pixels: Vec<Color32>,
}

/// Draws egui's output into an RGBA picture on the CPU.
#[derive(Default)]
pub struct Raster {
    textures: HashMap<TextureId, Texture>,
}

impl Raster {
    /// Takes the frame's texture changes (the font atlas, mostly).
    pub fn update(&mut self, delta: &egui::TexturesDelta) {
        for (id, deltas) in &delta.set {
            for d in deltas {
                let egui::ImageData::Color(img) = &d.image;
                let [w, h] = img.resolution();
                let src = img.pixels();
                match d.pos {
                    None => {
                        self.textures.insert(
                            *id,
                            Texture {
                                size: [w, h],
                                pixels: src.to_vec(),
                            },
                        );
                    }
                    Some([x0, y0]) => {
                        if let Some(t) = self.textures.get_mut(id) {
                            for y in 0..h {
                                for x in 0..w {
                                    let (tx, ty) = (x0 + x, y0 + y);
                                    if tx < t.size[0] && ty < t.size[1] {
                                        t.pixels[ty * t.size[0] + tx] = src[y * w + x];
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        for id in &delta.free {
            self.textures.remove(id);
        }
    }

    /// Rasterizes tessellated primitives into a `w` x `h` picture.
    pub fn draw(
        &self,
        prims: &[egui::ClippedPrimitive],
        ppp: f32,
        w: usize,
        h: usize,
        clear: Color32,
    ) -> Vec<Color32> {
        let mut img = vec![clear; w * h];
        for p in prims {
            let egui::epaint::Primitive::Mesh(mesh) = &p.primitive else {
                continue;
            };
            let tex = self.textures.get(&mesh.texture_id);
            let clip = Rect::from_min_max(
                Pos2::new(p.clip_rect.min.x * ppp, p.clip_rect.min.y * ppp),
                Pos2::new(p.clip_rect.max.x * ppp, p.clip_rect.max.y * ppp),
            );
            for tri in mesh.indices.as_chunks::<3>().0 {
                let v = [
                    &mesh.vertices[tri[0] as usize],
                    &mesh.vertices[tri[1] as usize],
                    &mesh.vertices[tri[2] as usize],
                ];
                fill_triangle(&mut img, w, h, clip, ppp, v, tex);
            }
        }
        img
    }
}

/// Fills one triangle: pixel centres inside it, colour and texture
/// interpolated, premultiplied "over" blending (as egui's GPU painters do).
fn fill_triangle(
    img: &mut [Color32],
    w: usize,
    h: usize,
    clip: Rect,
    ppp: f32,
    v: [&egui::epaint::Vertex; 3],
    tex: Option<&Texture>,
) {
    let p: Vec<(f32, f32)> = v.iter().map(|v| (v.pos.x * ppp, v.pos.y * ppp)).collect();
    let area = (p[1].0 - p[0].0) * (p[2].1 - p[0].1) - (p[1].1 - p[0].1) * (p[2].0 - p[0].0);
    if area.abs() < 1e-6 {
        return;
    }
    let min_x = p
        .iter()
        .map(|q| q.0)
        .fold(f32::MAX, f32::min)
        .max(clip.min.x)
        .max(0.0);
    let max_x = p
        .iter()
        .map(|q| q.0)
        .fold(f32::MIN, f32::max)
        .min(clip.max.x)
        .min(w as f32);
    let min_y = p
        .iter()
        .map(|q| q.1)
        .fold(f32::MAX, f32::min)
        .max(clip.min.y)
        .max(0.0);
    let max_y = p
        .iter()
        .map(|q| q.1)
        .fold(f32::MIN, f32::max)
        .min(clip.max.y)
        .min(h as f32);
    if min_x >= max_x || min_y >= max_y {
        return;
    }
    let col = |c: Color32| {
        [
            f32::from(c.r()),
            f32::from(c.g()),
            f32::from(c.b()),
            f32::from(c.a()),
        ]
    };
    let c = [col(v[0].color), col(v[1].color), col(v[2].color)];
    for y in (min_y.floor() as usize)..(max_y.ceil() as usize).min(h) {
        let py = y as f32 + 0.5;
        if py < clip.min.y || py > clip.max.y {
            continue;
        }
        for x in (min_x.floor() as usize)..(max_x.ceil() as usize).min(w) {
            let px = x as f32 + 0.5;
            if px < clip.min.x || px > clip.max.x {
                continue;
            }
            let w0 = ((p[1].0 - px) * (p[2].1 - py) - (p[1].1 - py) * (p[2].0 - px)) / area;
            let w1 = ((p[2].0 - px) * (p[0].1 - py) - (p[2].1 - py) * (p[0].0 - px)) / area;
            let w2 = 1.0 - w0 - w1;
            if w0 < -1e-4 || w1 < -1e-4 || w2 < -1e-4 {
                continue;
            }
            let mut s = [0.0f32; 4];
            for k in 0..4 {
                s[k] = (c[0][k] * w0 + c[1][k] * w1 + c[2][k] * w2) / 255.0;
            }
            if let Some(t) = tex {
                let u = v[0].uv.x * w0 + v[1].uv.x * w1 + v[2].uv.x * w2;
                let vv = v[0].uv.y * w0 + v[1].uv.y * w1 + v[2].uv.y * w2;
                let texel = sample(t, u, vv);
                for k in 0..4 {
                    s[k] *= texel[k];
                }
            }
            let d = &mut img[y * w + x];
            let inv = 1.0 - s[3];
            let out = |src: f32, dst: u8| {
                ((src * 255.0) + f32::from(dst) * inv)
                    .round()
                    .clamp(0.0, 255.0) as u8
            };
            *d = Color32::from_rgba_premultiplied(
                out(s[0], d.r()),
                out(s[1], d.g()),
                out(s[2], d.b()),
                out(s[3], d.a()),
            );
        }
    }
}

/// Bilinear sample (0..1 per channel) of a texture at `u`, `v` (0..1).
fn sample(t: &Texture, u: f32, v: f32) -> [f32; 4] {
    let [tw, th] = t.size;
    if tw == 0 || th == 0 {
        return [1.0; 4];
    }
    let x = (u * tw as f32 - 0.5).clamp(0.0, (tw - 1) as f32);
    let y = (v * th as f32 - 0.5).clamp(0.0, (th - 1) as f32);
    let (x0, y0) = (x.floor() as usize, y.floor() as usize);
    let (x1, y1) = ((x0 + 1).min(tw - 1), (y0 + 1).min(th - 1));
    let (fx, fy) = (x - x0 as f32, y - y0 as f32);
    let at = |x: usize, y: usize| t.pixels[y * tw + x];
    let mut out = [0.0f32; 4];
    for (k, o) in out.iter_mut().enumerate() {
        let ch = |c: Color32| f32::from(c.to_array()[k]) / 255.0;
        let top = ch(at(x0, y0)) * (1.0 - fx) + ch(at(x1, y0)) * fx;
        let bot = ch(at(x0, y1)) * (1.0 - fx) + ch(at(x1, y1)) * fx;
        *o = top * (1.0 - fy) + bot * fy;
    }
    out
}

/// `shot.png`, `shot-2.png`, `shot-3.png`, ...
pub fn part_path(path: &Path, part: u32) -> PathBuf {
    if part <= 1 {
        return path.to_path_buf();
    }
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "shot".into());
    path.with_file_name(format!("{stem}-{part}.png"))
}

/// Writes an RGBA picture as a PNG (8-bit RGBA, zlib-compressed).
pub fn write_png(path: &Path, w: usize, h: usize, pixels: &[Color32]) -> std::io::Result<()> {
    use std::io::Write;
    let mut raw = Vec::with_capacity((w * 4 + 1) * h);
    for row in pixels.chunks(w.max(1)) {
        raw.push(0u8);
        for c in row {
            raw.extend_from_slice(&[c.r(), c.g(), c.b(), 255]);
        }
    }
    let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    z.write_all(&raw)?;
    let idat = z.finish()?;

    let mut png = Vec::with_capacity(idat.len() + 64);
    png.extend_from_slice(b"\x89PNG\r\n\x1a\n");
    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&(w as u32).to_be_bytes());
    ihdr.extend_from_slice(&(h as u32).to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);
    chunk(&mut png, b"IHDR", &ihdr);
    chunk(&mut png, b"IDAT", &idat);
    chunk(&mut png, b"IEND", &[]);
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(path, png)
}

fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(kind);
    out.extend_from_slice(data);
    let mut c = Crc::new();
    c.update(kind);
    c.update(data);
    out.extend_from_slice(&c.finish().to_be_bytes());
}

/// CRC-32 (IEEE), as PNG chunks use.
struct Crc(u32);

impl Crc {
    fn new() -> Self {
        Crc(0xFFFF_FFFF)
    }
    fn update(&mut self, bytes: &[u8]) {
        for &b in bytes {
            let mut x = (self.0 ^ u32::from(b)) & 0xFF;
            for _ in 0..8 {
                x = if x & 1 != 0 {
                    0xEDB8_8320 ^ (x >> 1)
                } else {
                    x >> 1
                };
            }
            self.0 = (self.0 >> 8) ^ x;
        }
    }
    fn finish(self) -> u32 {
        self.0 ^ 0xFFFF_FFFF
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flags_and_part_names() {
        let args: Vec<String> = ["--page", "play", "--shot", "a\\play.png", "--scale", "1.25"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let f = Flags::parse(&args);
        assert_eq!(f.shot.as_deref(), Some(Path::new("a\\play.png")));
        assert_eq!(f.scale, Some(1.25));
        assert_eq!(
            part_path(Path::new("x/play.png"), 3),
            Path::new("x/play-3.png")
        );
        assert_eq!(Flags::parse(&["--scale".into(), "9".into()]).scale, None);
        assert_eq!(
            Flags::parse(&["--size".into(), "860x560".into()]).size,
            Some((860.0, 560.0))
        );
        assert_eq!(Flags::parse(&["--size".into(), "9x9".into()]).size, None);
    }

    #[test]
    fn crc_matches_the_png_reference() {
        let mut c = Crc::new();
        c.update(b"IEND");
        assert_eq!(c.finish(), 0xAE42_6082);
    }
}
