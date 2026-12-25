//! The device presets: whole sets of `settings.ini` lines the player applies from the menu's Preset row (pick one, then Enter or
//! A). A preset is applied only on that confirm, never at a start: the row keeps only which one was picked.
//!
//! Each is a `presets/<name>.ini` of `key = value` lines (`;` and `#` start a comment, `[sections]` are skipped), built in from
//! `native/presets`; a file of the same name in a `presets` folder beside the program is read in its place, so a player can edit
//! one. Keys are `settings.ini`'s (old names are taken by their new ones, `csr_game::settings::RENAMED_KEYS`), the menu's own
//! start options (by their key) and `console` (`series-s` or `series-x`). Only the lines a preset has are applied; every other
//! option stays as it is. A key or value this build does not take, or an option a variable fixes, is skipped and counted in the
//! menu's note.
//!
//! From larp (larp-hle `settings/presets.rs` and `presets/*.ini`, picks155x, GPL-3.0-or-later); the presets' contents are
//! larp-more-better's launcher presets (`packaging/frontier-launcher/bin/presets`, GPL-3.0-or-later, larp-frontier lineage).

use std::path::PathBuf;

use super::{State, extra, menu};

/// The Preset row's key, a `STARTS` entry.
pub(super) const ROW: &str = "preset";

/// A preset: its value in the menu's file, its file name, and its built-in text.
pub(super) struct Preset {
    pub(super) value: &'static str,
    pub(super) file: &'static str,
    pub(super) builtin: &'static str,
}

pub(super) const PRESETS: [Preset; 5] = [
    Preset { value: "series-s", file: "series-s.ini", builtin: include_str!("../../../../../presets/series-s.ini") },
    Preset { value: "xbox-series-x", file: "xbox-series-x.ini", builtin: include_str!("../../../../../presets/xbox-series-x.ini") },
    Preset { value: "ps5-pro", file: "ps5-pro.ini", builtin: include_str!("../../../../../presets/ps5-pro.ini") },
    Preset { value: "high-end-pc", file: "high-end-pc.ini", builtin: include_str!("../../../../../presets/high-end-pc.ini") },
    Preset { value: "low-end-6gb", file: "low-end-6gb.ini", builtin: include_str!("../../../../../presets/low-end-6gb.ini") },
];

/// The row's values: none picked first (its default), then the presets in their order.
pub(super) const VALUES: &[(&str, &str)] = &[
    ("", "look.preset.none"),
    ("series-s", "look.preset.series_s"),
    ("xbox-series-x", "look.preset.xbox_series_x"),
    ("ps5-pro", "look.preset.ps5_pro"),
    ("high-end-pc", "look.preset.high_end_pc"),
    ("low-end-6gb", "look.preset.low_end_6gb"),
];

/// The preset a value of the row names.
pub(super) fn by_value(value: &str) -> Option<&'static Preset> {
    PRESETS.iter().find(|p| p.value == value)
}

/// The preset's text: the file beside the program (`presets/<file>`) if there is one that reads, else the built-in one.
fn text(p: &Preset) -> String {
    let beside: Option<PathBuf> = std::env::current_exe().ok().and_then(|e| e.parent().map(|d| d.join("presets").join(p.file)));
    beside
        .and_then(|path| std::fs::read(path).ok())
        .map(|bytes| String::from_utf8_lossy(&bytes).trim_start_matches('\u{FEFF}').to_owned())
        .unwrap_or_else(|| p.builtin.to_owned())
}

/// A preset text's lines as `(key, value)`, keys lower case, old option names taken by their new ones.
pub(super) fn lines(text: &str) -> Vec<(String, String)> {
    text.lines()
        .map(|l| l.split([';', '#']).next().unwrap_or("").trim())
        .filter(|l| !l.is_empty() && !l.starts_with('['))
        .filter_map(|l| {
            let (k, v) = l.split_once('=')?;
            let k = k.trim().to_ascii_lowercase();
            let k = csr_game::settings::renamed_key(&k).map_or(k, str::to_owned);
            let v = v.trim();
            (!k.is_empty() && !v.is_empty()).then(|| (k, v.to_owned()))
        })
        .collect()
}

/// Applies `p`, as the menu's rows would (each change goes the way the row's own does: at once, at the title's frame reset, or
/// at the next start). Returns how many lines were applied and how many skipped.
pub(super) fn apply(s: &mut State, p: &Preset) -> (usize, usize) {
    let (mut applied, mut skipped) = (0, 0);
    for (key, value) in lines(&text(p)) {
        let done = if key == "console" {
            match value.as_str() {
                "series-s" | "series-x" if !menu::console_fixed() => {
                    if menu::series_s(s) != (value == "series-s") {
                        menu::switch_console(s);
                    }
                    true
                }
                _ => false,
            }
        } else if let Some(o) = s.opts.iter().position(|o| o.def.key == key) {
            // An option a variable fixes keeps the variable's value.
            match super::parse(s.opts[o].def, &value).filter(|_| s.opts[o].env.is_none()) {
                Some(pick) => {
                    if s.opts[o].wanted != pick {
                        menu::change(s, o, pick);
                    }
                    true
                }
                None => false,
            }
        } else if let Some(i) = extra::start(&key).filter(|&i| !extra::fixed(i) && key != ROW && key != super::picture::PRESET) {
            match start_value(i, &value) {
                Some(to) => {
                    if extra::current(s, i) != to {
                        extra::set(s, i, to);
                    }
                    true
                }
                None => false,
            }
        } else {
            false
        };
        if done {
            applied += 1;
        } else {
            skipped += 1;
            tracing::debug!(key, value, "settings: preset line not applied (no such option or value here, or fixed)");
        }
    }
    tracing::info!("settings       menu: preset {} applied ({applied} lines, {skipped} skipped)", p.value);
    (applied, skipped)
}

/// The index of a preset's `value` among start row `i`'s values: by the value as kept (`default`: the row's default), else by its
/// name (`on`, `off`: the row's On and Off, kept as 1 and 0).
fn start_value(i: usize, value: &str) -> Option<usize> {
    let values = extra::STARTS[i].values;
    let v = if value == "default" { "" } else { value };
    let named = format!("menu.choice.{}", v.to_ascii_lowercase().replace(' ', "_"));
    values.iter().position(|(x, _)| *x == v).or_else(|| values.iter().position(|(_, name)| *name == named))
}

/// The row confirmed on value `at`: the preset it names applied, with a note (none picked: the note asks for one).
pub(super) fn apply_at(s: &mut State, i: usize, at: usize) {
    let Some(&(value, _)) = extra::STARTS[i].values.get(at) else { return };
    let note = match by_value(value) {
        Some(p) => {
            extra::set(s, i, at);
            let (applied, skipped) = apply(s, p);
            crate::panels::f1::base::core::i18n::format("look.preset.applied", &[&applied, &skipped])
        }
        None => crate::panels::f1::base::core::i18n::text("look.preset.pick_first").to_owned(),
    };
    s.menu.note = Some(note);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::panels::f1::base::game::settings::SETTINGS;

    #[test]
    fn every_preset_names_options_and_values_this_build_takes() {
        // The console's own block: most of its values are offered rows.
        let console = lines(PRESETS[0].builtin);
        let offered = console
            .iter()
            .filter(|(k, v)| SETTINGS.iter().find(|s| s.key == k).is_some_and(|d| super::super::parse(d, v).is_some()))
            .count();
        assert!(offered * 10 >= console.len() * 7, "{offered} of {}", console.len());
        for p in &PRESETS {
            let lines = lines(p.builtin);
            assert!(lines.len() >= 10, "{} has {} lines", p.value, lines.len());
            for (key, value) in &lines {
                if key == "console" {
                    assert!(matches!(value.as_str(), "series-s" | "series-x"), "{}: console {value}", p.value);
                    continue;
                }
                if let Some(def) = SETTINGS.iter().find(|s| s.key == key) {
                    // The Series S console block has values of the title's own that no row offers (custom levels, grass at
                    // 0.8, ...): skipped and counted when applied.
                    let console = p.value == "series-s";
                    assert!(super::super::parse(def, value).is_some() || console, "{}: {key} = {value}", p.value);
                } else {
                    let i = extra::start(key).unwrap_or_else(|| panic!("{}: {key} is no option", p.value));
                    assert!(start_value(i, value).is_some(), "{}: {key} = {value}", p.value);
                }
            }
        }
    }

    #[test]
    fn lines_skip_comments_sections_and_blanks_and_take_old_names() {
        let got = lines("; head\n[picture]\n\nLOD_SCALE = 1.5 ; a note\nfoo =\nresolution=1920x1080\n# end\n");
        assert_eq!(got, [("object_detail_distance".to_owned(), "1.5".to_owned()), ("resolution".to_owned(), "1920x1080".to_owned())]);
    }

    #[test]
    fn each_preset_is_a_value_of_the_row_and_none_is_its_default() {
        let i = extra::start(ROW).expect("the preset row");
        assert_eq!(extra::STARTS[i].values[0].0, "");
        for p in &PRESETS {
            assert!(extra::STARTS[i].values.iter().any(|(v, _)| *v == p.value), "{}", p.value);
            assert_eq!(by_value(p.value).map(|q| q.file), Some(p.file));
        }
    }

    #[test]
    fn the_console_and_6_gb_presets_keep_frame_generation_off() {
        // Only the presets larp's had with it ask for frame generation (applied on confirm only); the console's own block and the
        // 6 GB one never.
        for p in [&PRESETS[0], &PRESETS[4]] {
            assert!(lines(p.builtin).iter().any(|(k, v)| k == "frame_generation" && v == "off"), "{}", p.value);
        }
    }
}
