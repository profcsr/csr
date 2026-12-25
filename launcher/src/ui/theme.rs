//! csr's look as tokens: a cool neutral surface ladder (page < inset <
//! panel < raised < hover < pressed) with hairlines instead of shadows, one
//! accent for the thing to act on and the selected state, status colours
//! only for status; the 4/8 spacing scale, radii, the type scale (Inter
//! with tabular digits, JetBrains Mono for logs, Space Grotesk for the one
//! big headline), Material Symbols icons, and motion. Pages and widgets
//! take every value from here.

use std::sync::{Arc, OnceLock};

use eframe::egui::{
    self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, FontTweak, Margin,
    Stroke, TextStyle, Theme, Vec2, Visuals,
};

const fn rgb(hex: u32) -> Color32 {
    Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

/// White at `a` (0-255) over anything: a premultiplied hairline colour.
const fn white_alpha(a: u8) -> Color32 {
    Color32::from_rgba_premultiplied(a, a, a, a)
}

// Surfaces, darkest first. Each step is a small luminance step.
pub const BG: Color32 = rgb(0x0D0E12);
pub const INSET: Color32 = rgb(0x111318);
pub const PANEL: Color32 = rgb(0x16181E);
pub const RAISED: Color32 = rgb(0x1F222A);
pub const HOVER: Color32 = rgb(0x292D37);
pub const PRESSED: Color32 = rgb(0x333845);

/// Hairlines: white at 8 % and 16 %.
pub const LINE: Color32 = white_alpha(20);
pub const LINE_STRONG: Color32 = white_alpha(41);

// Text levels (each >= 4.5:1 on the panel; disabled is not meant to be read).
pub const TEXT: Color32 = rgb(0xEEF0F5);
pub const TEXT_2: Color32 = rgb(0xA7ADBB);
pub const TEXT_3: Color32 = rgb(0x8A90A0);
pub const DISABLED: Color32 = rgb(0x5A5F6C);

/// csr signal: a warm pink-red, the one accent.
pub const ACCENT: Color32 = rgb(0xFF5F7E);
/// Text on a filled accent.
pub const ON_ACCENT: Color32 = rgb(0x1A0A0F);
/// The accent at 18 % over the panel: selected chips, segments, rail item.
pub const ACCENT_SOFT: Color32 = rgb(0x40252F);
/// The same at 26 %, for hover on a selected item.
pub const ACCENT_SOFT_HOVER: Color32 = rgb(0x532A37);
/// Accent text on the soft accent (6:1) or the panel (7.8:1).
pub const ACCENT_INK: Color32 = rgb(0xFF879E);

// Status: only for status, never for selection.
pub const GOOD: Color32 = rgb(0x45C48B);
pub const WARN: Color32 = rgb(0xF0B44C);
pub const BAD: Color32 = rgb(0xFF6B5E);

// Spacing scale.
pub const S1: f32 = 4.0;
pub const S2: f32 = 8.0;
pub const S3: f32 = 12.0;
pub const S4: f32 = 16.0;
pub const S5: f32 = 24.0;
pub const S6: f32 = 32.0;

// Radii, concentric where nested (card = panel - 8 px gap).
pub const R_PANEL: u8 = 20;
pub const R_CARD: u8 = 12;
pub const R_CHIP: u8 = 8;
/// A full pill (egui's radius is a byte; it is clamped to half the height).
pub const PILL: u8 = 255;
/// Inner margin of a panel: text sits 24 px from its edge.
pub const PANEL_PAD: i8 = 24;

// Control heights: hit areas reach 44 px with egui's interact radius.
pub const H_CONTROL: f32 = 40.0;
pub const H_LARGE: f32 = 48.0;
/// The rail's width.
pub const RAIL_W: f32 = 224.0;

// The type scale.
pub const T_SMALL: f32 = 13.0;
pub const T_BODY: f32 = 15.0;
pub const T_TITLE: f32 = 18.0;
pub const T_H2: f32 = 22.0;
pub const T_H1: f32 = 28.0;
pub const T_DISPLAY: f32 = 36.0;
/// Icons: 20 px in controls and rows, 24 px where they lead.
pub const ICON: f32 = 20.0;

// Motion, in seconds: hover and press, the default, panels. Ease-out.
pub const MOTION_FAST: f32 = 0.12;
pub const MOTION: f32 = 0.20;
pub const MOTION_PANEL: f32 = 0.32;

/// A motion time, or zero when Windows is set to show no animations.
pub fn motion(t: f32) -> f32 {
    if reduce_motion() { 0.0 } else { t }
}

/// Windows' "Animation effects" switch is off.
pub fn reduce_motion() -> bool {
    static REDUCE: OnceLock<bool> = OnceLock::new();
    *REDUCE.get_or_init(|| {
        #[cfg(windows)]
        {
            use windows::Win32::UI::WindowsAndMessaging::{
                SPI_GETCLIENTAREAANIMATION, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
                SystemParametersInfoW,
            };
            let mut on: i32 = 1;
            // SAFETY: the out pointer is a live BOOL-sized integer.
            let ok = unsafe {
                SystemParametersInfoW(
                    SPI_GETCLIENTAREAANIMATION,
                    0,
                    Some((&mut on as *mut i32).cast()),
                    SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
                )
            };
            ok.is_ok() && on == 0
        }
        #[cfg(not(windows))]
        false
    })
}

/// `a` at `t` over `b` (`t` = share of `a`).
pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let l = |x: u8, y: u8| (f32::from(x) * t + f32::from(y) * (1.0 - t)).round() as u8;
    Color32::from_rgb(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()))
}

/// Colours of a status.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Neutral,
    Accent,
    Good,
    Warn,
    Bad,
}

impl Tone {
    pub fn color(self) -> Color32 {
        match self {
            Tone::Neutral => TEXT_2,
            Tone::Accent => ACCENT,
            Tone::Good => GOOD,
            Tone::Warn => WARN,
            Tone::Bad => BAD,
        }
    }
    /// Background of a badge of this tone: the colour at 16 % over the panel.
    pub fn fill(self) -> Color32 {
        match self {
            Tone::Neutral => RAISED,
            Tone::Accent => ACCENT_SOFT,
            t => mix(t.color(), PANEL, 0.16),
        }
    }
    /// Text on that background (>= 6:1).
    pub fn ink(self) -> Color32 {
        match self {
            Tone::Neutral => TEXT_2,
            Tone::Accent => ACCENT_INK,
            t => mix(t.color(), Color32::WHITE, 0.8),
        }
    }
    /// The block behind a notice of this tone: 12 % over the page.
    pub fn wash(self) -> Color32 {
        match self {
            Tone::Neutral => PANEL,
            // Information, not alarm: a breath of the accent on the panel.
            Tone::Accent => mix(ACCENT, PANEL, 0.05),
            t => mix(t.color(), BG, 0.12),
        }
    }
    /// The icon a notice of this tone leads with.
    pub fn icon(self) -> char {
        match self {
            Tone::Good => icon::CHECK_CIRCLE,
            Tone::Warn => icon::WARNING,
            Tone::Bad => icon::ERROR,
            Tone::Neutral | Tone::Accent => icon::INFO,
        }
    }
}

/// The icons csr draws: Material Symbols Rounded code points. The bundled
/// subset holds exactly these (`assets/icons/material-symbols/icons.txt`),
/// so the whole set stays listed even where a page does not use one yet.
#[allow(dead_code)]
pub mod icon {
    pub const PLAY_CIRCLE: char = '\u{e1c4}';
    pub const TUNE: char = '\u{e429}';
    pub const DISPLAY: char = '\u{eb97}';
    pub const SPEED: char = '\u{e9e4}';
    pub const SHADERS: char = '\u{f720}';
    pub const SAVE: char = '\u{e161}';
    pub const MEMORY: char = '\u{e322}';
    pub const TERMINAL: char = '\u{eb8e}';
    pub const INFO: char = '\u{e88e}';
    pub const PLAY: char = '\u{e037}';
    pub const CHECK: char = '\u{e668}';
    pub const CHECK_CIRCLE: char = '\u{f0be}';
    pub const CLOSE: char = '\u{e5cd}';
    pub const CANCEL: char = '\u{e888}';
    pub const WARNING: char = '\u{f083}';
    pub const ERROR: char = '\u{f8b6}';
    pub const HELP: char = '\u{e8fd}';
    pub const FOLDER_OPEN: char = '\u{e2c8}';
    pub const COPY: char = '\u{e14d}';
    pub const REFRESH: char = '\u{e5d5}';
    pub const DELETE: char = '\u{e92e}';
    pub const STOP: char = '\u{e047}';
    pub const STOP_CIRCLE: char = '\u{ef71}';
    pub const SEARCH: char = '\u{ef7a}';
    pub const EXPAND_MORE: char = '\u{e5cf}';
    pub const CHEVRON_RIGHT: char = '\u{e5cc}';
    pub const ARROW_UP: char = '\u{e5d8}';
    pub const ARROW_DOWN: char = '\u{e5db}';
    pub const SCHEDULE: char = '\u{efd6}';
    pub const TIMER: char = '\u{e425}';
    pub const LOCK: char = '\u{e899}';
    pub const OPEN_IN_NEW: char = '\u{e89e}';
    pub const DOWNLOAD: char = '\u{f090}';
    pub const UPLOAD: char = '\u{f09b}';
    pub const RESTORE: char = '\u{e8b3}';
    pub const UNDO: char = '\u{e166}';
    pub const SETTINGS: char = '\u{e8b8}';
    pub const BOLT: char = '\u{ea0b}';
    pub const KEYBOARD: char = '\u{e312}';
    pub const DESCRIPTION: char = '\u{e873}';
    pub const BUG: char = '\u{e868}';
    pub const REMOVE: char = '\u{e15b}';
    pub const VERIFIED: char = '\u{ef76}';
    pub const MONITORING: char = '\u{f190}';
    pub const FOLDER: char = '\u{e2c7}';
    pub const ARCHIVE: char = '\u{e149}';
    pub const GPU: char = '\u{e30d}';
    pub const COMPUTER: char = '\u{e31e}';
    pub const DRIVE: char = '\u{f80e}';
    pub const UNCHECKED: char = '\u{e836}';
    pub const CIRCLE: char = '\u{ef4a}';
    pub const SCIENCE: char = '\u{ea4b}';
    pub const FACT_CHECK: char = '\u{f0c5}';
    pub const GAMEPAD: char = '\u{e30f}';
    pub const TV: char = '\u{e63b}';
    pub const FAVORITE: char = '\u{e87e}';
    pub const HISTORY: char = '\u{e8b3}';
    pub const BUILD: char = '\u{f8cd}';
}

/// The bundled faces (see CREDITS.md): Inter, JetBrains Mono, Space
/// Grotesk and the icon subset, with egui's own fonts kept as fallback.
pub fn install_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let defaults_prop = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    let defaults_mono = fonts
        .families
        .get(&FontFamily::Monospace)
        .cloned()
        .unwrap_or_default();
    // Each face is nudged so the middle of its ink sits on the middle of its
    // line box: then anything centred on a row (icons beside text, text in
    // pills) lines up optically. The offsets come from the fonts' own
    // metrics (see `optical_offset` and its test).
    let tweak = |f: f32| {
        Some(FontTweak {
            y_offset_factor: f,
            ..Default::default()
        })
    };
    let faces: [(&str, &'static [u8], Option<FontTweak>); 9] = [
        (
            "inter",
            include_bytes!("../../assets/fonts/inter/Inter-Regular.ttf"),
            tweak(INTER_NUDGE),
        ),
        (
            "inter-medium",
            include_bytes!("../../assets/fonts/inter/Inter-Medium.ttf"),
            tweak(INTER_NUDGE),
        ),
        (
            "inter-semibold",
            include_bytes!("../../assets/fonts/inter/Inter-SemiBold.ttf"),
            tweak(INTER_NUDGE),
        ),
        (
            "inter-bold",
            include_bytes!("../../assets/fonts/inter/Inter-Bold.ttf"),
            tweak(INTER_NUDGE),
        ),
        (
            "mono",
            include_bytes!("../../assets/fonts/jetbrains-mono/JetBrainsMono-Regular.ttf"),
            tweak(MONO_NUDGE),
        ),
        (
            "display",
            include_bytes!("../../assets/fonts/space-grotesk/SpaceGrotesk-SemiBold.ttf"),
            tweak(DISPLAY_NUDGE),
        ),
        (
            // The logo's face: Unbounded Black, cut to the letters c, s and r.
            "brand",
            include_bytes!("../../assets/fonts/unbounded/Unbounded-Black-csr.ttf"),
            None,
        ),
        (
            "icons",
            include_bytes!("../../assets/icons/material-symbols/MaterialSymbolsRounded-csr.ttf"),
            tweak(ICON_NUDGE),
        ),
        (
            "icons-filled",
            include_bytes!(
                "../../assets/icons/material-symbols/MaterialSymbolsRounded-csr-filled.ttf"
            ),
            tweak(ICON_NUDGE),
        ),
    ];
    for (name, bytes, tweak) in faces {
        let mut data = FontData::from_static(bytes);
        if let Some(t) = tweak {
            data = data.tweak(t);
        }
        fonts.font_data.insert(name.to_string(), Arc::new(data));
    }
    let chain = |first: &[&str], rest: &[String]| -> Vec<String> {
        first
            .iter()
            .map(|s| s.to_string())
            .chain(rest.iter().cloned())
            .collect()
    };
    fonts
        .families
        .insert(FontFamily::Proportional, chain(&["inter"], &defaults_prop));
    fonts
        .families
        .insert(FontFamily::Monospace, chain(&["mono"], &defaults_mono));
    for (family, first) in [
        ("medium", "inter-medium"),
        ("strong", "inter-semibold"),
        ("bold", "inter-bold"),
    ] {
        fonts.families.insert(
            FontFamily::Name(family.into()),
            chain(&[first, "inter"], &defaults_prop),
        );
    }
    fonts.families.insert(
        FontFamily::Name("display".into()),
        chain(&["display", "inter-bold"], &defaults_prop),
    );
    fonts.families.insert(
        FontFamily::Name("brand".into()),
        chain(&["brand", "inter-bold"], &defaults_prop),
    );
    fonts
        .families
        .insert(FontFamily::Name("icons".into()), vec!["icons".into()]);
    fonts.families.insert(
        FontFamily::Name("icons-filled".into()),
        vec!["icons-filled".into()],
    );
    ctx.set_fonts(fonts);
}

/// Font metrics in font units: line ascent and descent (the OS/2 typo
/// values these fonts use), cap height and x-height, units per em.
struct Metrics {
    ascent: f32,
    descent: f32,
    cap: f32,
    x: f32,
    upm: f32,
}

/// How far (in em) a face's optical middle sits below the middle of its
/// line box. Text: halfway up between the x-height and the cap height (the
/// middle of mixed-case words). Icons: the middle of the 24-unit design box.
const fn optical_offset(m: &Metrics) -> f32 {
    let line_mid = (m.ascent - m.descent) / 2.0;
    let ink_mid_from_top = m.ascent - (m.cap + m.x) / 4.0;
    (ink_mid_from_top - line_mid) / m.upm
}

const INTER: Metrics = Metrics {
    ascent: 1984.0,
    descent: -494.0,
    cap: 1490.0,
    x: 1118.0,
    upm: 2048.0,
};
const MONO: Metrics = Metrics {
    ascent: 1020.0,
    descent: -300.0,
    cap: 730.0,
    x: 550.0,
    upm: 1000.0,
};
const DISPLAY: Metrics = Metrics {
    ascent: 984.0,
    descent: -292.0,
    cap: 700.0,
    x: 486.0,
    upm: 1000.0,
};
/// Material Symbols: 960 units per em, glyphs drawn in the 0..960 box.
const ICONS: Metrics = Metrics {
    ascent: 1056.0,
    descent: -96.0,
    cap: 960.0,
    x: 960.0,
    upm: 960.0,
};
const INTER_NUDGE: f32 = -optical_offset(&INTER);
/// Where Inter's baseline sits in its line box, as a share of the font size
/// (ascent plus the nudge), for setting two sizes on one baseline.
pub const INTER_BASELINE: f32 = INTER.ascent / INTER.upm + INTER_NUDGE;
const MONO_NUDGE: f32 = -optical_offset(&MONO);
const DISPLAY_NUDGE: f32 = -optical_offset(&DISPLAY);
/// Icons: their design box is centred in the line already, but a solid
/// glyph reads lower than a word whose middle is set by its capitals, so
/// they sit 5 % of an em higher (measured on the gallery page).
const ICON_NUDGE: f32 = -optical_offset(&ICONS) - 0.05;

/// Inter 400: body text.
pub fn regular(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}
/// Inter 500: buttons, labels, list titles.
pub fn medium(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("medium".into()))
}
/// Inter 600: card titles, emphasis.
pub fn strong(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("strong".into()))
}
/// Inter 700: page titles, big numbers.
pub fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("bold".into()))
}
/// Space Grotesk 600: the one big headline.
/// The logo's wordmark face (only the letters of "csr").
pub fn brand(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("brand".into()))
}
pub fn display(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("display".into()))
}
/// JetBrains Mono: logs, file names, hashes.
pub fn mono(size: f32) -> FontId {
    FontId::new(size, FontFamily::Monospace)
}
/// An outlined icon.
pub fn icon_font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("icons".into()))
}
/// A filled icon (the selected rail item).
pub fn icon_filled(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("icons-filled".into()))
}

/// The dark style, whatever the Windows theme.
pub fn install_style(ctx: &egui::Context) {
    let anim = motion(MOTION_FAST);
    for theme in [Theme::Light, Theme::Dark] {
        ctx.style_mut_of(theme, |style| {
            style.text_styles = [
                (TextStyle::Small, regular(T_SMALL)),
                (TextStyle::Body, regular(T_BODY)),
                (TextStyle::Button, medium(T_BODY)),
                (TextStyle::Heading, strong(T_H2)),
                (TextStyle::Monospace, mono(T_SMALL)),
            ]
            .into();
            let s = &mut style.spacing;
            s.item_spacing = Vec2::new(S2, S2);
            s.button_padding = Vec2::new(S4, 10.0);
            // Rows of text stay tight; csr's own controls size themselves to 40+.
            s.interact_size = Vec2::new(40.0, 18.0);
            s.combo_width = 220.0;
            s.combo_height = 320.0;
            s.icon_width = 18.0;
            s.icon_width_inner = 10.0;
            s.menu_margin = Margin::same(6);
            s.window_margin = Margin::same(PANEL_PAD);
            s.scroll = egui::style::ScrollStyle {
                bar_width: 6.0,
                floating: true,
                ..egui::style::ScrollStyle::floating()
            };
            style.interaction.interact_radius = 4.0;
            style.animation_time = anim;
            style.visuals = visuals();
        });
    }
    ctx.set_theme(Theme::Dark);
}

fn visuals() -> Visuals {
    let mut v = Visuals::dark();
    let r = CornerRadius::same(R_CHIP);
    v.panel_fill = BG;
    v.window_fill = RAISED;
    v.window_stroke = Stroke::new(1.0, LINE_STRONG);
    v.window_corner_radius = CornerRadius::same(R_PANEL);
    v.menu_corner_radius = CornerRadius::same(R_CARD);
    v.extreme_bg_color = INSET;
    v.text_edit_bg_color = Some(INSET);
    v.faint_bg_color = PANEL;
    v.warn_fg_color = WARN;
    v.error_fg_color = BAD;
    v.override_text_color = Some(TEXT);
    v.weak_text_color = Some(TEXT_2);
    v.hyperlink_color = ACCENT_INK;
    v.selection.bg_fill = mix(ACCENT, BG, 0.35);
    v.selection.stroke = Stroke::new(1.0, ACCENT_INK);
    v.text_cursor.stroke = Stroke::new(2.0, ACCENT);
    v.collapsing_header_frame = false;
    v.indent_has_left_vline = false;
    v.disabled_alpha = 0.55;
    // Shadows only for what floats: menus, tooltips, dialogs.
    v.popup_shadow = egui::epaint::Shadow {
        offset: [0, 8],
        blur: 24,
        spread: 0,
        color: Color32::from_black_alpha(120),
    };
    v.window_shadow = DIALOG_SHADOW;

    let w = &mut v.widgets;
    w.noninteractive.bg_stroke = Stroke::new(1.0, LINE);
    w.noninteractive.fg_stroke = Stroke::new(1.0, TEXT);
    w.noninteractive.corner_radius = r;
    for (state, fill, stroke) in [
        (&mut w.inactive, RAISED, LINE),
        (&mut w.hovered, HOVER, LINE_STRONG),
        (&mut w.active, PRESSED, LINE_STRONG),
        (&mut w.open, HOVER, LINE_STRONG),
    ] {
        state.bg_fill = fill;
        state.weak_bg_fill = fill;
        state.corner_radius = r;
        state.bg_stroke = Stroke::new(1.0, stroke);
        state.fg_stroke = Stroke::new(1.0, TEXT);
        state.expansion = 0.0;
    }
    v
}

/// The shadow under a dialog (floating things only).
pub const DIALOG_SHADOW: egui::epaint::Shadow = egui::epaint::Shadow {
    offset: [0, 16],
    blur: 48,
    spread: 0,
    color: Color32::from_black_alpha(150),
};

/// Tracks whether the keyboard is driving the window (Tab, arrows, Enter,
/// Space since the last click): focus rings show only then.
pub fn track_input(ctx: &egui::Context) {
    use egui::{Event, Key};
    let (keys, pointer) = ctx.input(|i| {
        let keys = i.events.iter().any(|e| {
            matches!(
                e,
                Event::Key {
                    key: Key::Tab
                        | Key::ArrowUp
                        | Key::ArrowDown
                        | Key::ArrowLeft
                        | Key::ArrowRight
                        | Key::Enter
                        | Key::Space,
                    pressed: true,
                    ..
                }
            )
        });
        (keys, i.pointer.any_pressed())
    });
    let id = egui::Id::unique("csr.keyboard");
    if keys {
        ctx.data_mut(|d| d.insert_temp(id, true));
    } else if pointer {
        ctx.data_mut(|d| d.insert_temp(id, false));
    }
}

/// `--layout-debug`: outlines of laid-out rows, for checking alignment.
pub fn set_layout_debug(ctx: &egui::Context, on: bool) {
    ctx.data_mut(|d| d.insert_temp(egui::Id::unique("csr.layout-debug"), on));
}

pub fn layout_debug(ctx: &egui::Context) -> bool {
    ctx.data(|d| d.get_temp::<bool>(egui::Id::unique("csr.layout-debug")))
        .unwrap_or(false)
}

/// The keyboard is driving the window.
pub fn keyboard(ctx: &egui::Context) -> bool {
    ctx.data(|d| d.get_temp::<bool>(egui::Id::unique("csr.keyboard")))
        .unwrap_or(false)
}

/// The window icon: an accent rounded square with a play mark.
pub fn icon() -> egui::IconData {
    // The logo's app icon (assets/brand/csr-icon.svg), drawn at 64 px: RGBA rows.
    egui::IconData {
        rgba: include_bytes!("../../assets/brand/csr-icon-64.rgba").to_vec(),
        width: 64,
        height: 64,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// WCAG contrast ratio of two opaque colours.
    fn contrast(a: Color32, b: Color32) -> f32 {
        let lum = |c: Color32| {
            let ch = |v: u8| {
                let x = f32::from(v) / 255.0;
                if x <= 0.039_28 {
                    x / 12.92
                } else {
                    ((x + 0.055) / 1.055).powf(2.4)
                }
            };
            0.2126 * ch(c.r()) + 0.7152 * ch(c.g()) + 0.0722 * ch(c.b())
        };
        let (x, y) = (lum(a), lum(b));
        (x.max(y) + 0.05) / (x.min(y) + 0.05)
    }

    #[test]
    fn readable_text_meets_4_5_to_1() {
        for bg in [BG, INSET, PANEL, RAISED] {
            for fg in [TEXT, TEXT_2, TEXT_3, ACCENT, GOOD, WARN, BAD] {
                assert!(contrast(fg, bg) >= 4.5, "{fg:?} on {bg:?}");
            }
        }
        assert!(contrast(ON_ACCENT, ACCENT) >= 4.5);
        assert!(contrast(ACCENT_INK, ACCENT_SOFT) >= 4.5);
        assert!(contrast(ACCENT_INK, ACCENT_SOFT_HOVER) >= 4.5);
        for t in [
            Tone::Neutral,
            Tone::Accent,
            Tone::Good,
            Tone::Warn,
            Tone::Bad,
        ] {
            assert!(contrast(t.ink(), t.fill()) >= 4.5, "{t:?} badge");
            assert!(contrast(TEXT, t.wash()) >= 4.5, "{t:?} notice");
        }
        // The soft accent is what the tokens say: 18 % over the panel.
        assert_eq!(mix(ACCENT, PANEL, 0.18), ACCENT_SOFT);
        assert_eq!(mix(ACCENT, PANEL, 0.26), ACCENT_SOFT_HOVER);
    }

    #[test]
    fn tokens_hold_their_rules() {
        assert_eq!(mix(Color32::WHITE, Color32::BLACK, 1.0), Color32::WHITE);
        assert_eq!(mix(Color32::WHITE, Color32::BLACK, 0.0), Color32::BLACK);
        // Concentric: a card inside a panel with an 8 px gap.
        assert_eq!(R_PANEL - 8, R_CARD);
        for s in [S1, S2, S3, S4, S5, S6] {
            assert_eq!(s % 4.0, 0.0);
        }
        const { assert!(MOTION_FAST < MOTION && MOTION < MOTION_PANEL && MOTION_PANEL <= 0.4) };
        assert_eq!(icon().rgba.len(), 64 * 64 * 4);
    }

    #[test]
    fn faces_are_nudged_to_their_optical_middle() {
        // The icon's design box is centred in its line already (lifted 5 %
        // for optics); text ink sits a little low and is lifted by under 5 %.
        assert!(optical_offset(&ICONS).abs() < 1e-6);
        assert!((ICON_NUDGE + 0.05).abs() < 1e-6);
        for n in [INTER_NUDGE, MONO_NUDGE, DISPLAY_NUDGE] {
            assert!(n < 0.0 && n > -0.06, "{n}");
        }
    }
}
