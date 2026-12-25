//! The overlay's type: Inter for the words and JetBrains Mono for the figures that line up
//! (both SIL Open Font License 1.1, bundled with their licences in `assets/fonts`), their
//! outlines rasterised by fontdue on the processor, each glyph once per size ([`Glyph`]).
//!
//! The fonts are read on a thread of their own ([`warm`], from the layer's start), so that no
//! present waits for them: until they are ready ([`ready`] says none) the overlay draws with
//! its pixel font (`super::super::font`), and so it does if a font cannot be read. Figures are
//! tabular: Inter's `tnum` forms (its GSUB table), so that a changing number does not shift.
//! A character neither font has (Chinese, Japanese, Korean...) comes from Windows' own fonts,
//! as the pixel font's do (`font::rasterize_unicode`).

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

/// A face of the overlay's type.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Face {
    /// Inter 400.
    Regular,
    /// Inter 500.
    Medium,
    /// Inter 600.
    Semibold,
    /// JetBrains Mono 400 (logs, hashes, figures in columns).
    Mono,
    /// JetBrains Mono 500.
    MonoMedium,
    /// Unbounded 900, cut down to the letters of the "csr" wordmark (SIL Open Font License 1.1,
    /// `assets/fonts/unbounded/OFL.txt`); any other character comes from Windows' fonts.
    Brand,
}

const FACES: [Face; 6] = [Face::Regular, Face::Medium, Face::Semibold, Face::Mono, Face::MonoMedium, Face::Brand];

fn bytes(face: Face) -> &'static [u8] {
    match face {
        Face::Regular => include_bytes!("../../../../assets/fonts/Inter-Regular.ttf"),
        Face::Medium => include_bytes!("../../../../assets/fonts/Inter-Medium.ttf"),
        Face::Semibold => include_bytes!("../../../../assets/fonts/Inter-SemiBold.ttf"),
        Face::Mono => include_bytes!("../../../../assets/fonts/JetBrainsMonoNL-Regular.ttf"),
        Face::MonoMedium => include_bytes!("../../../../assets/fonts/JetBrainsMonoNL-Medium.ttf"),
        Face::Brand => include_bytes!("../../../../assets/fonts/unbounded/Unbounded-Black-csr.ttf"),
    }
}

/// A font read: its outlines, its figures' tabular forms (glyph to glyph), and its heights in
/// ems (the capitals' and the ascent and descent).
struct Font {
    font: fontdue::Font,
    tabular: HashMap<u16, u16>,
    cap: f32,
    x_height: f32,
    ascent: f32,
    descent: f32,
}

/// The overlay's fonts, read.
pub struct Fonts {
    fonts: Vec<Font>,
}

/// A glyph rasterised at one size: its coverage (rows of `w`), where it stands from the pen at
/// the baseline (`left`, and `top` above it), and how far it moves the pen.
pub struct Glyph {
    pub w: u32,
    pub h: u32,
    pub left: i32,
    pub top: i32,
    pub advance: f32,
    pub cover: Vec<u8>,
}

static FONTS: OnceLock<Option<Fonts>> = OnceLock::new();

/// The glyphs rasterised so far, by face, size (in quarter pixels) and glyph (or, for a
/// character from Windows' fonts, the character with the top bit set).
type Key = (Face, u32, u32);
static GLYPHS: Mutex<Option<HashMap<Key, Arc<Glyph>>>> = Mutex::new(None);
/// Past this many glyphs the cache starts again (a long session in several languages).
const MOST_GLYPHS: usize = 6000;

/// Reads the fonts on a thread of their own, once; [`ready`] has them when it is done.
pub fn warm() {
    static STARTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !STARTED.load(std::sync::atomic::Ordering::Relaxed) && !STARTED.swap(true, std::sync::atomic::Ordering::AcqRel) {
        let started = std::thread::Builder::new().name("csr-overlay-fonts".into()).spawn(|| {
            load();
        });
        if started.is_err() {
            tracing::warn!("overlay: no thread to read the fonts on; they are read when first drawn");
        }
    }
}

/// The fonts, if they are read (none while they are being read, or if they could not be).
pub fn ready() -> Option<&'static Fonts> {
    FONTS.get().and_then(Option::as_ref)
}

/// The fonts, read here if no thread has read them yet (none if they cannot be).
pub fn load() -> Option<&'static Fonts> {
    FONTS
        .get_or_init(|| {
            let start = std::time::Instant::now();
            let read = Fonts::read();
            match &read {
                Ok(_) => tracing::debug!(ms = start.elapsed().as_millis() as u64, "overlay: fonts read"),
                Err(e) => tracing::warn!(error = %e, "overlay: the fonts could not be read; the pixel font is drawn"),
            }
            read.ok()
        })
        .as_ref()
}

impl Fonts {
    fn read() -> Result<Fonts, String> {
        let mut fonts = Vec::with_capacity(FACES.len());
        for face in FACES {
            let data = bytes(face);
            let font = fontdue::Font::from_bytes(data, fontdue::FontSettings { scale: 40.0, ..Default::default() })
                .map_err(|e| format!("{face:?}: {e}"))?;
            let em = font.units_per_em();
            let parsed = ttf_parser::Face::parse(data, 0).map_err(|e| format!("{face:?}: {e}"))?;
            let tabular = tabular_figures(&parsed);
            let cap = parsed.capital_height().map_or(0.7, |c| f32::from(c) / em);
            let x_height = parsed.x_height().map_or(cap * 0.75, |x| f32::from(x) / em);
            let (ascent, descent) = (f32::from(parsed.ascender()) / em, -f32::from(parsed.descender()) / em);
            fonts.push(Font { font, tabular, cap, x_height, ascent, descent });
        }
        Ok(Fonts { fonts })
    }

    fn font(&self, face: Face) -> &Font {
        &self.fonts[face as usize]
    }

    /// The capitals' height of `face` at `px`.
    pub fn cap(&self, face: Face, px: f32) -> f32 {
        self.font(face).cap * px
    }

    /// The lowercase letters' height of `face` at `px`.
    pub fn x_height(&self, face: Face, px: f32) -> f32 {
        self.font(face).x_height * px
    }

    /// The ascent and descent of `face` at `px`.
    pub fn extent(&self, face: Face, px: f32) -> (f32, f32) {
        let f = self.font(face);
        (f.ascent * px, f.descent * px)
    }

    /// The glyph `c` takes in `face` (its tabular form for a figure), or none if the face has
    /// none for it.
    fn index(&self, face: Face, c: char) -> Option<u16> {
        let f = self.font(face);
        let i = f.font.lookup_glyph_index(c);
        (i != 0).then(|| f.tabular.get(&i).copied().unwrap_or(i))
    }

    /// `c` in `face` at `px` (none for a space or a character drawn by nothing).
    pub fn glyph(&self, face: Face, px: f32, c: char) -> Option<Arc<Glyph>> {
        let q = (px * 4.0).round().max(4.0) as u32;
        let px = q as f32 / 4.0;
        let (key, own) = match self.index(face, c) {
            Some(i) => ((face, q, u32::from(i)), true),
            None => ((face, q, 0x8000_0000 | c as u32), false),
        };
        let mut held = GLYPHS.lock().unwrap_or_else(|e| e.into_inner());
        let cache = held.get_or_insert_with(HashMap::new);
        if let Some(g) = cache.get(&key) {
            return Some(g.clone());
        }
        let g = if own {
            let (m, cover) = self.font(face).font.rasterize_indexed(key.2 as u16, px);
            Glyph {
                w: m.width as u32,
                h: m.height as u32,
                left: m.xmin,
                top: m.ymin + m.height as i32,
                advance: m.advance_width,
                cover,
            }
        } else {
            system_glyph(c, px, self.cap(face, px))?
        };
        if cache.len() >= MOST_GLYPHS {
            cache.clear();
        }
        let g = Arc::new(g);
        cache.insert(key, g.clone());
        Some(g)
    }

    /// How far `c` moves the pen in `face` at `px`.
    pub fn advance(&self, face: Face, px: f32, c: char) -> f32 {
        if c == ' ' {
            let f = self.font(face);
            return f.font.metrics(' ', px).advance_width;
        }
        self.glyph(face, px, c).map_or(0.0, |g| g.advance)
    }

    /// How wide `text` is in `face` at `px`, with `track` more after each character.
    pub fn width(&self, face: Face, px: f32, track: f32, text: &str) -> f32 {
        let n = text.chars().count();
        text.chars().map(|c| self.advance(face, px, c)).sum::<f32>() + track * n.saturating_sub(1) as f32
    }
}

/// A character the fonts have not got, from Windows' own (in the cell the pixel font gives
/// such a character: as wide as its columns, and a little taller than the type).
fn system_glyph(c: char, px: f32, cap: f32) -> Option<Glyph> {
    let columns = csr_core::i18n::char_width(c).max(1) as f32;
    let (w, h) = ((px * 0.56 * columns).round().max(1.0) as u32, (px * 1.2).round().max(1.0) as u32);
    let traditional = csr_core::i18n::language() == "zh-TW";
    let cover = super::super::font::rasterize_unicode(c, w, h, traditional)?;
    // The cell's middle on the capitals' middle.
    let top = (cap / 2.0 + h as f32 / 2.0).round() as i32;
    Some(Glyph { w, h, left: 0, top, advance: w as f32 + px * 0.04, cover })
}

/// The figures' tabular forms in `face`'s `tnum` feature: each single substitution of its
/// lookups, glyph to glyph.
fn tabular_figures(face: &ttf_parser::Face) -> HashMap<u16, u16> {
    use ttf_parser::gsub::{SingleSubstitution, SubstitutionSubtable};
    let mut out = HashMap::new();
    let Some(gsub) = face.tables().gsub else { return out };
    let Some(feature) = gsub.features.find(ttf_parser::Tag::from_bytes(b"tnum")) else { return out };
    let glyphs: Vec<u16> = "0123456789".chars().filter_map(|c| face.glyph_index(c)).map(|g| g.0).collect();
    for lookup in feature.lookup_indices {
        let Some(lookup) = gsub.lookups.get(lookup) else { continue };
        for i in 0..lookup.subtables.len() {
            let Some(SubstitutionSubtable::Single(single)) = lookup.subtables.get::<SubstitutionSubtable>(i) else { continue };
            for &g in &glyphs {
                let id = ttf_parser::GlyphId(g);
                let to = match single {
                    SingleSubstitution::Format1 { coverage, delta } => {
                        coverage.get(id).map(|_| (i32::from(g) + i32::from(delta)) as u16)
                    }
                    SingleSubstitution::Format2 { coverage, substitutes } => {
                        coverage.get(id).and_then(|at| substitutes.get(at)).map(|s| s.0)
                    }
                };
                if let Some(to) = to {
                    out.entry(g).or_insert(to);
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_face_reads_and_has_tabular_figures_where_it_should() {
        let f = load().expect("the bundled fonts read");
        // Inter's figures are proportional unless asked: its `tnum` forms are found.
        for face in [Face::Regular, Face::Medium, Face::Semibold] {
            assert_eq!(f.font(face).tabular.len(), 10, "{face:?}");
            let widths: Vec<f32> = "0123456789".chars().map(|c| f.advance(face, 16.0, c)).collect();
            assert!(widths.iter().all(|w| (w - widths[0]).abs() < 0.01), "{face:?}: {widths:?}");
        }
        // JetBrains Mono is monospaced as it is.
        let widths: Vec<f32> = "0Wi.".chars().map(|c| f.advance(Face::Mono, 16.0, c)).collect();
        assert!(widths.iter().all(|w| (w - widths[0]).abs() < 0.01), "{widths:?}");
    }

    #[test]
    fn glyphs_are_kept_per_size_and_a_space_has_no_picture() {
        let f = load().expect("the bundled fonts read");
        let a = f.glyph(Face::Regular, 15.0, 'g').expect("g");
        let b = f.glyph(Face::Regular, 15.0, 'g').expect("g");
        assert!(Arc::ptr_eq(&a, &b));
        assert!(a.h > 0 && a.top < a.h as i32, "g descends below the baseline");
        assert!(f.advance(Face::Regular, 15.0, ' ') > 2.0);
        assert!(f.width(Face::Semibold, 15.0, 0.0, "Frame time") > f.width(Face::Regular, 13.0, 0.0, "Frame time"));
    }

    /// `cargo test --release -p csr-pc --lib overlay_fonts_read_time -- --ignored --nocapture`
    #[test]
    #[ignore = "timing"]
    fn overlay_fonts_read_time() {
        let start = std::time::Instant::now();
        let f = Fonts::read().expect("read");
        println!("fonts read in {:?}", start.elapsed());
        std::hint::black_box(f);
    }
}
