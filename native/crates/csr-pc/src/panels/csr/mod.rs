//! The csr overlay (base feel of the csr project): the performance panel of F9 and the
//! settings menu of F10 in csr's own look, drawn on the processor into panes the renderer lays
//! over the picture ([`crate::panels::Pane`]). The engine underneath keeps its own panels; these
//! stand in their place while `CSR_OVERLAY` is on (the default; `0` gives back the
//! engine's own look).
//!
//! What a panel is: rows of spans on a grid of columns ([`Panel`]), drawn by [`ui::grid`] in
//! Inter and JetBrains Mono ([`ui::text`]), or by the pixel font ([`font`]) for the characters
//! the bundled fonts have not got. Ported from the larp overlay (`larp-gpu` `overlay`), GPL-3.0.
#![allow(dead_code, reason = "the larp overlay's whole toolkit, of which the panels here use most")]

pub(crate) mod alerts;
pub(crate) mod awards;
pub(crate) mod classic;
pub(crate) mod compile;
pub(crate) mod font;
pub(crate) mod layout;
pub(crate) mod menu;
pub(crate) mod perf;
pub(crate) mod small;
pub(crate) mod toast;
pub(crate) mod ui;

/// The colour of a span of text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Heading,
    Text,
    Dim,
    /// A value as it stands.
    Value,
    /// A value fixed elsewhere (by the environment).
    Fixed,
    /// "Takes effect at once".
    Now,
    /// "Takes effect at the next start".
    Later,
    /// A colour of its own (the performance panel's memory pools).
    Rgb([u8; 3]),
}

/// What a row is, which sets its height and its background.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Band {
    Plain,
    /// The panel's title row.
    Title,
    /// The row the cursor is on.
    Selected,
    /// A thin row with a line across.
    Rule,
    /// A bar graph across the row, oldest bar first, the newest against
    /// the right margin: each bar's height (255 the row's) and colour.
    /// Its spans are not drawn. The second list is of dashed lines across
    /// the row, drawn over the bars: each's height (the bars' scale) and
    /// colour (the performance panel's frame-time targets).
    Bars(Vec<(u8, Tone)>, Vec<(u8, [u8; 3])>),
    /// A row of two lines' height whose first span is drawn at twice the
    /// size (each of its characters takes two columns); the other spans
    /// stand on its baseline.
    Head,
    /// A thin bar across the row, `thick` pixels high before scaling, a
    /// pixel below the row's top: a dim track, the parts laid on it from
    /// the left (each's length in 65,535ths of the track, and its colour),
    /// and a light mark across the row's height at `mark` (the same
    /// scale). The row is three pixels higher than the bar. Its spans are
    /// not drawn.
    Meter { parts: Vec<(u16, [u8; 3])>, mark: Option<u16>, thick: u8 },
}

/// Text at a column of the panel's grid.
#[derive(Debug, Clone, PartialEq)]
pub struct Span {
    pub column: u16,
    pub text: String,
    pub tone: Tone,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub band: Band,
    pub spans: Vec<Span>,
}

/// A panel: rows of spans on a grid `columns` characters wide (what is
/// past the edge is cut).
#[derive(Debug, Clone, PartialEq)]
pub struct Panel {
    pub columns: u16,
    pub rows: Vec<Row>,
}

/// The columns kept clear between a row's left text and a value held
/// against its right edge, by [`Panel::fit`].
const FIT_GAP: u16 = 2;

impl Panel {
    /// Widens the panel to what its rows need, at least `least` columns, and
    /// moves every span held against the right edge (its last column the
    /// edge's) out with it. A row needs a span that ends past the edge, and
    /// a value at the edge [`FIT_GAP`] columns clear of the text before it.
    /// The panels lay their values against a width their English labels fit
    /// in; translated labels run longer ("não nomeada por nenhum pool" is 27
    /// columns of a 30-column panel), and a fixed width drew them under their
    /// values. A head row's first span takes two columns a character.
    pub fn fit(mut self, least: u16) -> Self {
        let edge = self.columns;
        let width = |row: &Row, i: usize| {
            let big = if row.band == Band::Head && i == 0 { 2 } else { 1 };
            csr_core::i18n::display_width(&row.spans[i].text) as u16 * big
        };
        let mut wanted = edge.max(least);
        for row in &self.rows {
            if matches!(row.band, Band::Bars(..) | Band::Meter { .. } | Band::Rule) {
                continue;
            }
            let mut spans: Vec<(u16, u16)> =
                (0..row.spans.len()).map(|i| (row.spans[i].column, row.spans[i].column + width(row, i))).collect();
            spans.sort_unstable();
            let mut reach = 0u16;
            for (start, end) in spans {
                if end == edge && start > 0 && reach > 0 {
                    // Moved out by what it lacks, it ends that far past the edge.
                    wanted = wanted.max(edge + (reach + FIT_GAP).saturating_sub(start));
                } else {
                    wanted = wanted.max(end);
                }
                reach = reach.max(end);
            }
        }
        let moved = wanted - edge;
        if moved > 0 {
            for row in &mut self.rows {
                for i in 0..row.spans.len() {
                    if row.spans[i].column + width(row, i) == edge && row.spans[i].column > 0 {
                        row.spans[i].column += moved;
                    }
                }
            }
        }
        self.columns = wanted;
        self
    }
}

/// A place a panel is drawn at, each with a panel of its own: the middle
/// of the output (the menu's, [`show`]), its top left corner
/// ([`show_in_corner`]), the middle of its top ([`show_at_top`]) and the
/// alerts' toast at its right edge ([`toast`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Place {
    Middle = 0,
    Corner = 1,
    Top = 2,
    Toast = 3,
}

/// Whether csr's own look draws the overlays (`CSR_OVERLAY`: on unless `0` or `off`).
pub(crate) fn on() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| {
        let said = std::env::var("CSR_OVERLAY").unwrap_or_default();
        !matches!(said.trim().to_ascii_lowercase().as_str(), "0" | "off" | "false" | "no")
    })
}

/// Straight-alpha RGBA pixels as a pane's texels (blue in the lowest byte, then green, red and
/// the cover; the colours multiplied by the cover).
pub(crate) fn texels(pixels: &[[u8; 4]]) -> Vec<u32> {
    pixels
        .iter()
        .map(|&[r, g, b, a]| {
            let part = |c: u8| (u32::from(c) * u32::from(a) + 127) / 255;
            u32::from(a) << 24 | part(r) << 16 | part(g) << 8 | part(b)
        })
        .collect()
}

#[cfg(test)]
mod shots {
    //! Pictures of csr's panels over a grey that stands for the game, for review: written where
    //! `CSR_OVERLAY_SHOTS` says, nothing otherwise (`cargo test -p csr-pc --lib panels::csr::shots`).
    use super::*;

    fn write(to: &std::path::Path, name: &str, output: [u32; 2], at: [u32; 2], (w, h, px): (u32, u32, Vec<[u8; 4]>)) {
        let mut rgb = vec![0u8; (output[0] * output[1] * 3) as usize];
        for y in 0..output[1] {
            for x in 0..output[0] {
                let ground = [70u8, 78, 92];
                let (px_, py) = (x.wrapping_sub(at[0]), y.wrapping_sub(at[1]));
                let c = if px_ < w && py < h { px[(py * w + px_) as usize] } else { [0, 0, 0, 0] };
                let a = u32::from(c[3]);
                let i = ((y * output[0] + x) * 3) as usize;
                for k in 0..3 {
                    rgb[i + k] = ((u32::from(c[k]) * a + u32::from(ground[k]) * (255 - a)) / 255) as u8;
                }
            }
        }
        std::fs::write(to.join(name), crate::render::pictures::png(output, &rgb)).unwrap();
    }

    #[test]
    fn pictures_of_the_panels() {
        let Some(to) = std::env::var_os("CSR_OVERLAY_SHOTS").map(std::path::PathBuf::from) else { return };
        std::fs::create_dir_all(&to).unwrap();
        let fonts = ui::text::load().expect("the bundled fonts read");
        let mut times: Vec<f32> = (0..3600).map(|i| 33.3 + ((i * 37 % 11) as f32 - 5.0) * 0.4).collect();
        times[3500] = 80.0;
        let mut numbers = super::super::figures::Figures::of_frames(&times);
        numbers.card = Some(78.0);
        numbers.processor = Some([38.0, 55.0]);
        numbers.memory = Some([7 << 30, 6 << 30]);
        numbers.shown = Some(60);
        let output = [1920, 1080];
        let facts = perf::tests_facts(output);
        let panel = perf::tests_medium(&times, &numbers, &facts).fit(30);
        let k = ui::grid::scale(&panel, Place::Corner, (output[0], output[1]), 0.75).unwrap();
        write(&to, "f9-medium.png", output, [15, 15], ui::grid::raster(&panel, Place::Corner, k, fonts));
        // F9 with frame generation: XeSS 2x by Intel's swap chain, its rows under the head and the rate shown in brackets.
        let mut fg_facts = facts.clone();
        fg_facts.fg = Some(perf::tests::fg_sample());
        let panel = perf::tests_medium(&times, &numbers, &fg_facts).fit(30);
        let k = ui::grid::scale(&panel, Place::Corner, (output[0], output[1]), 0.75).unwrap();
        write(&to, "f9-medium-fg.png", output, [15, 15], ui::grid::raster(&panel, Place::Corner, k, fonts));
        // F10: the larp menu's classic panel, the Frames tab, browsing and choosing the generator.
        for (name, editing) in [("f10-classic.png", false), ("f10-classic-choosing.png", true)] {
            let panel = classic::panel(&classic::tests::sample(editing));
            let (w, h, px) = classic::paint(&panel, output[0], output[1]).unwrap();
            write(&to, name, output, [(output[0] - w) / 2, (output[1] - h) / 2], (w, h, px));
        }
        let s = perf::Snapshot { fps: 30.0, shown: Some(60), frame_ms: 33.3, low1_fps: Some(27.0) };
        let look = small::Look { opacity: 0.5, colours: [[0, 0, 0], [22, 22, 26], [0, 0, 0], [8, 8, 10]], detail: true, corner: None };
        write(&to, "f9-small.png", output, [15, 15], small::paint(&s, 1080, 1.0, look, fonts));
        let panel = toast::panel("Achievement unlocked", "Welcome to the city");
        let k = ui::grid::scale(&panel, Place::Toast, (output[0], output[1]), 0.75).unwrap();
        write(&to, "toast.png", output, [800, 15], ui::grid::raster(&panel, Place::Toast, k, fonts));
        // The achievements' page (the engine's data, csr's look), with keys and with a PlayStation pad.
        for (name, prompts) in [("awards-keys.png", super::super::awards::Prompts::Keys), ("awards-playstation.png", super::super::awards::Prompts::PlayStation)] {
            let pane = awards::paint(&awards::sample(prompts), output, fonts).unwrap();
            write(&to, name, output, [0, 0], (output[0], output[1], unpremultiplied(&pane.texels)));
        }
        // The pipeline windows: before play (without and with "Play now", at 150 % DPI), in play.
        let places = compile::Places { size: [36.0, 16.4], margin: 2.2, button: [[2.2, 12.2], [8.6, 2.5]], close: [[32.6, 0.6], [2.8, 2.2]] };
        let before = compile::Before { part: 0.43, left: Some(std::time::Duration::from_secs(341)), begins: false, made_of: Some([1234, 2870]) };
        for (name, k, pointer) in [
            ("compile-before.png", 1.0f32, compile::Pointer::default()),
            ("compile-before-play-now.png", 1.5, compile::Pointer { over_button: true, button: true, over_close: false }),
        ] {
            let size = [(36.0 * 16.0 * k).ceil() as u32, (16.4 * 16.0 * k).ceil() as u32];
            let picture = compile::before_play(&before, pointer, &places, size, k, fonts);
            write(&to, name, [size[0] + 60, size[1] + 60], [30, 30], picture);
        }
        let done = compile::Before { begins: true, ..before };
        write(&to, "compile-before-done.png", [636, 323], [30, 30], compile::before_play(&done, compile::Pointer::default(), &places, [576, 263], 1.0, fonts));
        write(&to, "compile-in-play.png", output, [720, 900], compile::in_play(true, 312, [480, 119], 1.0, fonts));
        // F10's new rows: Display > Photos, Controls > Controller speaker, and the alerts' row with its status line.
        let picture = menu::paint(&f10(), output[0], output[1]).unwrap();
        write(&to, "f10-photos-speaker.png", output, [0, 0], picture);
        let picture = menu::paint(&f10_alerts(), output[0], output[1]).unwrap();
        write(&to, "f10-alerts.png", output, [0, 0], picture);
    }

    /// Premultiplied texels as straight RGBA.
    fn unpremultiplied(texels: &[u32]) -> Vec<[u8; 4]> {
        texels
            .iter()
            .map(|&t| {
                let a = t >> 24;
                let c = |shift: u32| if a == 0 { 0 } else { ((t >> shift & 0xFF) * 255 / a).min(255) as u8 };
                [c(16), c(8), c(0), a as u8]
            })
            .collect()
    }

    fn words() -> menu::Words {
        menu::Words {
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

    fn row(label: &str, value: &str, values: &[&str], control: menu::Control) -> menu::Line {
        menu::Line::Row {
            label: label.into(),
            value: value.into(),
            values: values.iter().map(|v| (*v).to_owned()).collect(),
            control,
            dim: false,
            pending: false,
            tags: Vec::new(),
        }
    }

    /// F10 as the menu hands it: the Display tab's photos and the controller speaker's rows (a picture of the rows' look; their texts are
    /// the catalogs' English).
    fn f10() -> menu::Look {
        use csr_core::i18n::text;
        let folders = [text("look.photo_folder.data"), text("look.photo_folder.photos"), text("look.photo_folder.pictures")];
        menu::Look {
            chinese: false,
            title: "Settings".into(),
            tabs: ["Display", "Controls", "HUD", "Achievements", "Memory", "Upscaling", "Frames", "Performance"].map(String::from).to_vec(),
            tab: 0,
            lines: vec![
                menu::Line::Heading(text("look.section.photos").into()),
                row(text("look.start.photo_export.label"), "On", &["On", "Off"], menu::Control::Switch(true)),
                row(text("look.start.photo_location.label"), folders[1], &folders, menu::Control::Choice),
                menu::Line::Heading(text("look.section.pad_speaker").into()),
                row(text("setting.ds_speaker.label"), "On", &["Off", "On"], menu::Control::Switch(true)),
                row(text("setting.ds_speaker_gain.label"), "+3", &["-12", "-6", "-3", "0", "+3", "+6"], menu::Control::Choice),
                row(text("setting.ds_police_radio.label"), "On", &["Off", "On"], menu::Control::Switch(true)),
            ],
            picked: Some(2),
            help_title: text("look.start.photo_location.label").into(),
            help_text: text("look.start.photo_location.about").into(),
            options: folders.iter().enumerate().map(|(i, f)| ((*f).to_owned(), i == 1)).collect(),
            choosing: Some(1),
            notes: vec!["Takes effect at once.\t".into()],
            foot_note: None,
            pad: false,
            playstation: false,
            ask_reset: false,
            see: 0,
            text: 1.0,
            words: words(),
            shortcut: None,
            expert: false,
            search: None,
            live: None,
            waiting: None,
            bar: None,
        }
    }

    /// The HUD tab with the performance alerts' row picked: its line says the last alert and this session's counts.
    fn f10_alerts() -> menu::Look {
        use csr_core::i18n::{format, text};
        let last = format("alerts.status.last", &[&"VRAM 9.6 of 10.0 GB: at the budget", &text("alerts.hint.vram"), &42]);
        let session = format("alerts.status.session", &[&"video memory 1, slow frames 2"]);
        menu::Look {
            tab: 2,
            lines: vec![
                menu::Line::Heading(text("look.section.alerts").into()),
                row(text("setting.perf_alerts.label"), "important", &["off", "important", "all"], menu::Control::Choice),
                row(text("setting.alert_frames.label"), "On", &["Off", "On"], menu::Control::Switch(true)),
                row(text("setting.alert_vram.label"), "On", &["Off", "On"], menu::Control::Switch(true)),
                row(text("setting.alert_shaders.label"), "On", &["Off", "On"], menu::Control::Switch(true)),
            ],
            picked: Some(1),
            help_title: text("setting.perf_alerts.label").into(),
            help_text: text("setting.perf_alerts.about").into(),
            options: ["off", "important", "all"].iter().enumerate().map(|(i, o)| ((*o).to_owned(), i == 1)).collect(),
            notes: vec![format!("Takes effect at once.\t{last} {session}")],
            ..f10()
        }
    }
}
