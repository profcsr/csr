//! F10 in the larp menu's classic panel (`larp-hle` `settings/menu.rs`, `classic_panel`): a text
//! panel in the middle, 76 columns, the title row with the pages (the one shown in brackets),
//! a line of how many of the page's options are changed and wait for the next start with the
//! row counter, fourteen rows of label, value and when it takes effect (the value in `< >` while
//! it is being chosen, a `*` before a changed one), what the row picked does, when its change
//! counts, a status line and the keys. Drawn by the grid (`super::ui::grid`) as the larp overlay
//! drew it. The rows, their values and what changing them does are the menu's
//! (`crate::panels::f1`): this file only lays out [`Sheet`], which the menu fills.
//!
//! The pages are larp's four (Picture, Controls, Untested, Pad), each a plain list of rows with
//! no section headings, the page's line above them as larp drew it; the menu says which row is on
//! which page (`crate::panels::f1` `look::classic::pages`).

use super::ui::{grid, text};
use super::{Band, Panel, Place, Row, Span, Tone};

use csr_core::i18n;

/// The panel's width in characters (larp's classic panel's).
pub(crate) const COLUMNS: u16 = 76;
/// Rows shown at once; the list scrolls past them.
pub(crate) const VISIBLE: usize = 14;
const LABEL_AT: u16 = 2;
const VALUE_AT: u16 = 34;
const WHEN_AT: u16 = 60;
/// Rows of the picked row's description, and of when its change counts.
const ABOUT_ROWS: usize = 2;
const EFFECT_ROWS: usize = 2;

/// When a row's change counts, as its column says it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum When {
    Now,
    Reset,
    Start,
    /// An environment variable fixes it.
    Env,
    /// A preset: picking one replaces other rows (the larp menu's Controls profile).
    Preset,
    /// A key to bind (Enter, then the key).
    Rebind,
    /// Something Enter does.
    Action,
    /// Waiting for the key to bind.
    Listening,
}

/// A line of the list: a section's heading or a row.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Line {
    Heading(String),
    Row {
        label: String,
        value: String,
        when: Option<When>,
        /// Not at its default (a `*` before the label).
        changed: bool,
        /// Nothing here answers it, or this PC can run none of its values but the default: its label drawn dim.
        dim: bool,
        /// How its value is drawn: [`Tone::Value`], dim where this PC cannot run it, [`Tone::Later`] for a warning.
        value_tone: Tone,
    },
}

/// What the classic panel shows, filled by the menu from its state.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Sheet {
    pub(crate) title: String,
    /// The page's line under the title, before the counts (larp's `menu.page_about.*`).
    pub(crate) head: String,
    /// The keys' line at the bottom.
    pub(crate) hints: String,
    pub(crate) tabs: Vec<String>,
    pub(crate) tab: usize,
    /// The page's lines, headings among them.
    pub(crate) lines: Vec<Line>,
    /// The line of the row picked.
    pub(crate) picked: usize,
    /// The first line shown.
    pub(crate) top: usize,
    /// The value the cursor is on while one is being chosen.
    pub(crate) editing: Option<String>,
    /// How many of the page's options are changed, and how many wait for the next start.
    pub(crate) changed: usize,
    pub(crate) waiting: usize,
    pub(crate) about: String,
    pub(crate) effect: String,
    pub(crate) effect_tone: Tone,
    pub(crate) status: String,
}

fn span(column: u16, text: impl Into<String>, tone: Tone) -> Span {
    Span { column, text: text.into(), tone }
}

fn row(band: Band, spans: Vec<Span>) -> Row {
    Row { band, spans }
}

fn rule() -> Row {
    row(Band::Rule, Vec::new())
}

/// `text` in lines of at most `width` columns, broken between words (a word longer than a
/// line is cut).
pub(crate) fn wrap(text: &str, width: usize) -> Vec<String> {
    let mut lines = Vec::new();
    for paragraph in text.split('\n') {
        let mut line = String::new();
        for word in paragraph.split_whitespace() {
            let needed = i18n::display_width(&line) + usize::from(!line.is_empty()) + i18n::display_width(word);
            if !line.is_empty() && needed > width {
                lines.push(std::mem::take(&mut line));
            }
            if !line.is_empty() {
                line.push(' ');
            }
            line.push_str(word);
            while i18n::display_width(&line) > width {
                let cut: String = line.chars().take(width).collect();
                line = line.chars().skip(width).collect();
                lines.push(cut);
            }
        }
        if !line.is_empty() {
            lines.push(line);
        }
    }
    lines
}

/// `lines` kept to `most`, the last one ending in `…` where some were left out.
fn at_most(mut lines: Vec<String>, most: usize, width: usize) -> Vec<String> {
    if lines.len() > most {
        lines.truncate(most);
        if let Some(last) = lines.last_mut() {
            let keep = width.saturating_sub(1);
            if i18n::display_width(last) > keep {
                *last = last.chars().take(keep).collect();
            }
            last.push('…');
        }
    }
    lines.resize(most, String::new());
    lines
}

/// The window of tab names shown in the title row: the picked one and as many of its neighbours
/// as fit in `room` columns (each name takes its width and four), the next ones first.
fn tab_window(tabs: &[String], tab: usize, room: u16) -> std::ops::Range<usize> {
    let width = |i: usize| i18n::display_width(&tabs[i]) as u16 + 4;
    if tabs.is_empty() {
        return 0..0;
    }
    let tab = tab.min(tabs.len() - 1);
    let (mut from, mut to, mut used) = (tab, tab + 1, width(tab));
    loop {
        let mut grew = false;
        if to < tabs.len() && used + width(to) <= room {
            used += width(to);
            to += 1;
            grew = true;
        }
        if from > 0 && used + width(from - 1) <= room {
            used += width(from - 1);
            from -= 1;
            grew = true;
        }
        if !grew {
            return from..to;
        }
    }
}

/// The title row: the title, then the pages against the right edge, the one shown in brackets.
fn title_row(sheet: &Sheet) -> Row {
    let title_width = i18n::display_width(&sheet.title) as u16;
    let mut spans = vec![span(1, sheet.title.clone(), Tone::Heading)];
    let room = (COLUMNS - 2).saturating_sub(title_width + 3);
    let shown = tab_window(&sheet.tabs, sheet.tab, room);
    let used: u16 = shown.clone().map(|i| i18n::display_width(&sheet.tabs[i]) as u16 + 4).sum();
    let mut column = (COLUMNS - 2).saturating_sub(used);
    for i in shown {
        let name = &sheet.tabs[i];
        let (text, tone) = if i == sheet.tab { (format!("[{name}]"), Tone::Value) } else { (format!(" {name} "), Tone::Dim) };
        let width = i18n::display_width(&text) as u16 + 2;
        spans.push(span(column, text, tone));
        column += width;
    }
    row(Band::Title, spans)
}

/// The first line shown, so that the picked one is among the [`VISIBLE`] lines from it (with
/// its section's heading where that is the line before it), from `top` as it was.
pub(crate) fn keep_in_view(top: usize, picked: usize, lines: &[Line]) -> usize {
    let len = lines.len();
    let mut top = top.min(len.saturating_sub(VISIBLE));
    let first = if picked > 0 && matches!(lines.get(picked - 1), Some(Line::Heading(_))) { picked - 1 } else { picked };
    if first < top {
        top = first;
    } else if picked >= top + VISIBLE {
        top = picked + 1 - VISIBLE;
    }
    top
}

fn when_text(when: When) -> (&'static str, Tone) {
    match when {
        When::Now => (i18n::text("menu.when.now"), Tone::Now),
        When::Reset => (i18n::text("menu.when.reset"), Tone::Now),
        When::Start => (i18n::text("menu.when.start"), Tone::Later),
        When::Env => (i18n::text("menu.when.env"), Tone::Fixed),
        When::Preset => (i18n::text("menu.when.preset"), Tone::Now),
        When::Rebind => (i18n::text("menu.when.rebind"), Tone::Now),
        When::Action => (i18n::text("menu.when.action"), Tone::Now),
        When::Listening => (i18n::text("menu.when.listening"), Tone::Later),
    }
}

/// The classic panel of `sheet`.
pub(crate) fn panel(sheet: &Sheet) -> Panel {
    let mut rows = vec![title_row(sheet)];
    // The page's counts and the row counter, against the right.
    let rows_count = sheet.lines.iter().filter(|l| matches!(l, Line::Row { .. })).count();
    let at = sheet.lines[..sheet.picked.min(sheet.lines.len())].iter().filter(|l| matches!(l, Line::Row { .. })).count() + 1;
    let mut info = Vec::new();
    if sheet.changed > 0 {
        info.push(i18n::format("menu.changed_count", &[&sheet.changed]));
    }
    if sheet.waiting > 0 {
        info.push(i18n::format("menu.restart_count", &[&sheet.waiting]));
    }
    let info = info.join(" · ");
    let counter_at = WHEN_AT + 6;
    // The page's line first, cut with `~` to the room the counts leave (larp's).
    let info_at = counter_at.saturating_sub(i18n::display_width(&info) as u16 + 2);
    let room = if info.is_empty() { usize::from(counter_at.saturating_sub(3)) } else { usize::from(info_at.saturating_sub(3)) };
    let about: String = if i18n::display_width(&sheet.head) <= room {
        sheet.head.clone()
    } else {
        let mut cut = String::new();
        for c in sheet.head.chars() {
            if i18n::display_width(&cut) + i18n::char_width(c) + 1 > room {
                break;
            }
            cut.push(c);
        }
        cut.push('~');
        cut
    };
    let mut head = vec![span(1, about, Tone::Dim)];
    if !info.is_empty() {
        head.push(span(info_at, info, if sheet.waiting > 0 { Tone::Later } else { Tone::Text }));
    }
    head.push(span(counter_at, format!("{}/{}", at.min(rows_count), rows_count), Tone::Dim));
    rows.push(row(Band::Plain, head));
    rows.push(rule());
    for slot in 0..VISIBLE {
        let n = sheet.top + slot;
        let Some(line) = sheet.lines.get(n) else {
            rows.push(row(Band::Plain, Vec::new()));
            continue;
        };
        match line {
            Line::Heading(name) => rows.push(row(Band::Plain, vec![span(1, name.clone(), Tone::Dim)])),
            Line::Row { label, value, when, changed, dim, value_tone } => {
                let selected = n == sheet.picked;
                let label_tone = if *dim { Tone::Dim } else if selected { Tone::Heading } else { Tone::Text };
                let mut spans = vec![span(LABEL_AT, label.clone(), label_tone)];
                if *changed {
                    spans.push(span(LABEL_AT - 1, "*", Tone::Later));
                }
                let editing = sheet.editing.as_ref().filter(|_| selected);
                let fixed = *when == Some(When::Env);
                let value_tone = if fixed { Tone::Fixed } else { *value_tone };
                let value = match editing {
                    Some(e) => format!("< {e} >"),
                    None => value.clone(),
                };
                let long = i18n::display_width(&value) as u16 >= WHEN_AT - VALUE_AT;
                spans.push(span(VALUE_AT, value, value_tone));
                if let Some(when) = when.filter(|_| !long) {
                    let (text, tone) = when_text(when);
                    spans.push(span(WHEN_AT, text, tone));
                }
                rows.push(row(if selected { Band::Selected } else { Band::Plain }, spans));
            }
        }
    }
    rows.push(rule());
    let width = usize::from(COLUMNS - 2);
    for line in at_most(wrap(&sheet.about, width), ABOUT_ROWS, width) {
        rows.push(row(Band::Plain, vec![span(1, line, Tone::Text)]));
    }
    for line in at_most(wrap(&sheet.effect, width), EFFECT_ROWS, width) {
        rows.push(row(Band::Plain, vec![span(1, line, sheet.effect_tone)]));
    }
    let status = at_most(wrap(&sheet.status, width), 1, width).remove(0);
    rows.push(row(Band::Plain, vec![span(1, status, Tone::Later)]));
    rows.push(rule());
    rows.push(row(Band::Plain, vec![span(1, sheet.hints.clone(), Tone::Dim)]));
    Panel { columns: COLUMNS, rows }
}

/// The classic panel's picture for an output `w` x `h`, as the larp overlay drew its menu (none
/// while the fonts are not read, or where it does not fit).
pub(crate) fn paint(panel: &Panel, w: u32, h: u32) -> Option<(u32, u32, Vec<[u8; 4]>)> {
    let fonts = text::load()?;
    let k = grid::scale(panel, Place::Middle, (w, h), 0.75)?;
    let (pw, ph, pixels) = grid::raster(panel, Place::Middle, k, fonts);
    (pw > 0 && ph > 0 && pw <= w && ph <= h).then_some((pw, ph, pixels))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    fn line(label: &str, value: &str, when: Option<When>, changed: bool) -> Line {
        Line::Row { label: label.into(), value: value.into(), when, changed, dim: false, value_tone: Tone::Value }
    }

    /// A page as the menu fills it: Picture, its frame generation rows, the generator picked and being chosen.
    pub(crate) fn sample(editing: bool) -> Sheet {
        let mut lines = vec![
            line("Frame generation", "2x", Some(When::Now), true),
            line("Frame generator", "XeSS", Some(When::Now), true),
            line("XeLL tick", "default (on)", Some(When::Now), false),
            line("Frame Warp", "default (off)", Some(When::Now), false),
            line("FSR FG swap chain", "default (auto)", Some(When::Start), false),
            line("NVIDIA Reflex", "default (on)", Some(When::Now), false),
            line("Anti-Lag 2", "on", Some(When::Env), false),
            line("Motion blur", "default (title)", Some(When::Now), false),
        ];
        lines.push(Line::Row { label: "Motion blur limit".into(), value: "default".into(), when: None, changed: false, dim: true, value_tone: Tone::Dim });
        let tabs = ["Picture", "Controls", "Untested", "Pad"].map(String::from).to_vec();
        Sheet {
            title: "Settings".into(),
            head: "Read in the title's code.".into(),
            hints: i18n::text(if editing { "menu.hints.edit" } else { "menu.hints.browse" }).to_owned(),
            tabs,
            tab: 0,
            top: 0,
            picked: 1,
            editing: editing.then(|| "MVFG".to_owned()),
            changed: 2,
            waiting: 0,
            about: "What generates the pictures between the title's frames: AMD FSR, Intel XeSS, NVIDIA DLSS where the card has it, or MVFG, ours from the title's motion vectors (2x to 6x on any card).".into(),
            effect: "Takes effect at once.".into(),
            effect_tone: Tone::Now,
            status: "Frame generation: 2x by XeSS 2.1".into(),
            lines,
        }
    }

    #[test]
    fn the_classic_panel_has_larps_rows_and_columns() {
        let panel = panel(&sample(false));
        assert_eq!(panel.columns, COLUMNS);
        // Title, counts, rule, 14 rows, rule, 2 about, 2 effect, status, rule, hints.
        assert_eq!(panel.rows.len(), 3 + VISIBLE + 1 + ABOUT_ROWS + EFFECT_ROWS + 1 + 1 + 1);
        assert_eq!(panel.rows[0].band, Band::Title);
        assert!(panel.rows[0].spans.iter().any(|s| s.text == "[Picture]"));
        assert!(panel.rows[1].spans.iter().any(|s| s.column == 1 && s.text == "Read in the title's code."), "{:?}", panel.rows[1]);
        let picked = &panel.rows[3 + 1];
        assert_eq!(picked.band, Band::Selected);
        let at = |column: u16| picked.spans.iter().find(|s| s.column == column).map(|s| s.text.as_str());
        assert_eq!((at(LABEL_AT), at(VALUE_AT), at(LABEL_AT - 1)), (Some("Frame generator"), Some("XeSS"), Some("*")));
        assert!(panel.rows[1].spans.iter().any(|s| s.text == "2/9"), "{:?}", panel.rows[1]);
        let editing = super::panel(&sample(true));
        assert!(editing.rows[4].spans.iter().any(|s| s.text == "< MVFG >"));
        assert_eq!(editing.rows.last().unwrap().spans[0].text, i18n::text("menu.hints.edit"));
        // Every span inside the panel's width but the tabs', which are laid to fit.
        for r in &panel.rows[1..] {
            for s in &r.spans {
                assert!(s.column + i18n::display_width(&s.text) as u16 <= COLUMNS, "{s:?}");
            }
        }
    }

    #[test]
    fn the_title_shows_the_tab_and_as_many_neighbours_as_fit() {
        let tabs: Vec<String> = ["Display", "Controls", "HUD", "Achievements", "Memory", "Upscaling", "Frames", "Performance", "Lighting"].map(String::from).to_vec();
        let shown = tab_window(&tabs, 6, 60);
        assert!(shown.contains(&6));
        let used: u16 = shown.clone().map(|i| tabs[i].len() as u16 + 4).sum();
        assert!(used <= 60);
        assert_eq!(tab_window(&tabs, 0, 200), 0..tabs.len());
        let row = title_row(&sample(false));
        let last = row.spans.last().unwrap();
        assert!(last.column + i18n::display_width(&last.text) as u16 <= COLUMNS);
    }

    #[test]
    fn the_list_scrolls_to_the_picked_row_with_its_heading() {
        let lines: Vec<Line> = (0..40).map(|i| if i % 5 == 0 { Line::Heading(format!("S{i}")) } else { line("a", "b", None, false) }).collect();
        assert_eq!(keep_in_view(0, 3, &lines), 0);
        assert_eq!(keep_in_view(0, 20, &lines), 20 + 1 - VISIBLE);
        // The first row of a section brings its heading with it.
        assert_eq!(keep_in_view(30, 21, &lines), 20);
        assert_eq!(keep_in_view(99, 39, &lines), 40 - VISIBLE);
    }

    #[test]
    fn long_texts_wrap_between_words_and_are_cut_with_a_mark() {
        assert_eq!(wrap("one two three", 7), ["one two", "three"]);
        assert_eq!(wrap("abcdefghij", 4), ["abcd", "efgh", "ij"]);
        let cut = at_most(wrap("a b c d e f", 3), 2, 3);
        assert_eq!(cut, ["a b", "c …"]);
        assert_eq!(at_most(Vec::new(), 2, 10), ["", ""]);
    }
}
