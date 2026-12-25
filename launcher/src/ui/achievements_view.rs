//! The Achievements page: what the program's offline record holds
//! (`%LOCALAPPDATA%\csr\Achievements\progress.txt`), newest first, and the
//! switch that turns the service on.
//!
//! TODO: names and descriptions. The record keeps only ids and times; show
//! names once the engine records them (its toast takes a name when known).

use eframe::egui;

use super::App;
use super::theme;
use super::widgets::{self, Cell};
use crate::fsutil::Stamp;
use crate::i18n::{tr, trf};

/// The native program's record (`progress.txt`: `id percent unix-seconds` a
/// line, `#` a comment): those got (100 %, with a time), newest first.
pub fn parse_progress(text: &str) -> Vec<(String, u64)> {
    let mut got: Vec<(String, u64)> = Vec::new();
    for line in text.lines() {
        let n: Option<Vec<u64>> = line
            .split_ascii_whitespace()
            .map(|x| x.parse().ok())
            .collect();
        let Some([id, percent, at]) = n.as_deref() else {
            continue;
        };
        if *percent < 100 || *id == 0 {
            continue;
        }
        let id = id.to_string();
        match got.iter_mut().find(|(i, _)| *i == id) {
            // Of two lines for one, the earliest time counts.
            Some(e) => e.1 = if e.1 == 0 { *at } else { e.1.min((*at).max(1)) },
            None => got.push((id, *at)),
        }
    }
    got.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    got
}

/// Where the native program keeps its record: `%LOCALAPPDATA%\\csr\\Achievements`.
pub fn native_record() -> Option<std::path::PathBuf> {
    let local = std::path::PathBuf::from(std::env::var_os("LOCALAPPDATA")?);
    Some(local.join("csr").join("Achievements").join("progress.txt"))
}

impl App {
    pub(super) fn achievements_page(&mut self, ui: &mut egui::Ui) {
        widgets::page_title(ui, tr("nav.achievements"), tr("ach.title"), tr("ach.sub"));
        let s = &mut self.settings;
        widgets::card(ui, |ui| {
            widgets::body(ui, |ui| {
                widgets::row(ui, tr("ach.toggle"), tr("ach.toggle.desc"), |ui| {
                    widgets::switch(ui, &mut s.achievements, tr("ach.toggle"))
                });
            });
        });
        ui.add_space(theme::S4);
        let file = native_record().unwrap_or_default();
        let list = std::fs::read_to_string(&file)
            .map(|t| parse_progress(&t))
            .unwrap_or_default();
        widgets::card(ui, |ui| {
            widgets::head(ui, tr("ach.list"), None, |ui| {
                widgets::badge(
                    ui,
                    &trf("ach.count", &[("n", &list.len().to_string())]),
                    theme::Tone::Neutral,
                );
            });
            widgets::body(ui, |ui| {
                if list.is_empty() {
                    widgets::weak(ui, tr("ach.none"));
                } else {
                    let rows = list
                        .iter()
                        .map(|(id, at)| {
                            let t = Stamp::from_unix(*at);
                            vec![
                                Cell::text(trf("ach.id", &[("id", id)])),
                                Cell::num(format!("{} {:02}:{:02}", t.date(), t.hour, t.minute)),
                            ]
                        })
                        .collect();
                    widgets::table(ui, &[tr("ach.col.id"), tr("ach.col.time")], 180.0, rows);
                }
                widgets::small_weak(ui, &trf("ach.file", &[("f", &self.shown_path(&file))]));
            });
        });
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_native_record_lists_what_is_got() {
        let l = super::parse_progress(
            "# id percent unlocked_unix\n1 100 1766400000\n2 40 0\n5 100 1766500000\nx y z\n1 100 1766300000\n",
        );
        assert_eq!(
            l,
            [("5".to_string(), 1766500000), ("1".to_string(), 1766300000)]
        );
    }
}
