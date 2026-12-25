//! The About page: what csr is, its licence and promises, a pointer to
//! CREDITS.md (the credits live in the repository).

use eframe::egui::{self, RichText};

use super::App;
use super::shell;
use super::theme::{self, Tone};
use super::widgets;
use crate::i18n::tr;

impl App {
    pub(super) fn about_page(&mut self, ui: &mut egui::Ui) {
        widgets::page_title(ui, tr("nav.about"), tr("about.title"), tr("about.sub"));
        widgets::card(ui, |ui| {
            widgets::body(ui, |ui| {
                widgets::fact(ui, tr("about.version"), |ui| {
                    ui.label(
                        RichText::new(env!("CARGO_PKG_VERSION")).font(theme::medium(theme::T_BODY)),
                    );
                });
                widgets::fact(ui, tr("about.licence"), |ui| {
                    widgets::badge(ui, "GPL-3.0-or-later", Tone::Neutral);
                });
                ui.add_space(theme::S1);
                for k in ["about.never_uploads", "about.never_downloads"] {
                    widgets::check_line(ui, Some(true), theme::GOOD, tr(k));
                }
            });
        });
        ui.add_space(theme::S4);
        // The credits, in CREDITS.md's order: the two projects csr stands on
        // first; everyone else by name in the file.
        widgets::card(ui, |ui| {
            widgets::head(ui, tr("about.credits.title"), None, |_| {});
            widgets::body(ui, |ui| {
                for k in ["about.credits.hustler", "about.credits.larp"] {
                    widgets::check_line(ui, Some(true), theme::GOOD, tr(k));
                }
                let credits = self.folders.root().join("CREDITS.md");
                widgets::fact(ui, tr("about.credits.rest"), |ui| {
                    if widgets::ghost_icon(
                        ui,
                        theme::icon::FOLDER_OPEN,
                        tr("about.credits.open"),
                        credits.is_file(),
                    )
                    .clicked()
                    {
                        shell::open_path(&credits);
                    }
                });
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_about_text_exists() {
        crate::i18n::set_lang(crate::i18n::Lang::En);
        for k in [
            "about.credits.title",
            "about.credits.hustler",
            "about.credits.larp",
            "about.credits.rest",
            "about.credits.open",
        ] {
            assert_ne!(tr(k), k, "missing text {k}");
        }
    }
}
