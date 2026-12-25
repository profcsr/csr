//! The settings share code card (Options page): copy a code for these
//! settings, or paste one, preview what it would change, and apply it with
//! one Undo.

use eframe::egui;

use super::App;
use super::theme::{self, Tone};
use super::widgets;
use crate::config::options::OptionDef;
use crate::config::share::{self, Line, Target};
use crate::config::{Choice, Console};
use crate::i18n::{tr, trf};

/// How many preview lines are listed (the rest is counted).
const SHOWN: usize = 40;

fn option_word(o: &OptionDef, w: &str) -> String {
    match w {
        "on" => tr("glance.on").to_string(),
        "off" => tr("glance.off").to_string(),
        c => tr(&o.choice_key(c)).to_string(),
    }
}

/// What a preview line is called and what it changes, as text.
fn line_text(l: &Line) -> (String, String, String) {
    match l.target {
        Target::Console => {
            let word = |k: &str| {
                Console::from_key(k)
                    .map(|c| tr(c.label_key()).to_string())
                    .unwrap_or_default()
            };
            (tr("console.label").to_string(), word(&l.from), word(&l.to))
        }
        Target::Setting(s) => (
            tr(&s.title_key()).to_string(),
            super::play::value_label(s.key, &l.from),
            super::play::value_label(s.key, &l.to),
        ),
        Target::Option(o) => (
            tr(&o.title_key()).to_string(),
            option_word(o, &l.from),
            option_word(o, &l.to),
        ),
        Target::ProfileUse => {
            let word = |v: &str| {
                tr(if v == "1" {
                    "profile.use.mine"
                } else {
                    "profile.use.preset"
                })
                .to_string()
            };
            (tr("profile.title").to_string(), word(&l.from), word(&l.to))
        }
        Target::Profile(f) => {
            let word = |v: &str| match v {
                "" => tr("profile.preset").to_string(),
                "1" => tr("glance.on").to_string(),
                v => v.to_string(),
            };
            (tr(&f.title_key()).to_string(), word(&l.from), word(&l.to))
        }
    }
}

impl App {
    pub(super) fn share_card(&mut self, ui: &mut egui::Ui) {
        let mut copy = false;
        let mut check = false;
        let mut clear = false;
        let mut apply = false;
        let running = self.running();
        widgets::card(ui, |ui| {
            widgets::head(ui, tr("share.title"), Some(tr("share.desc")), |_| {});
            widgets::body(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = theme::S2;
                    if widgets::secondary_icon(ui, theme::icon::COPY, tr("share.copy"), true)
                        .clicked()
                    {
                        copy = true;
                    }
                });
                ui.add_space(theme::S2);
                ui.add(
                    egui::TextEdit::singleline(&mut self.share_input)
                        .hint_text(tr("share.paste"))
                        .desired_width(f32::INFINITY),
                );
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = theme::S2;
                    if widgets::secondary_icon(
                        ui,
                        theme::icon::CHECK_CIRCLE,
                        tr("share.check"),
                        !self.share_input.trim().is_empty(),
                    )
                    .clicked()
                    {
                        check = true;
                    }
                    if self.share_preview.is_some()
                        && widgets::ghost(ui, tr("share.clear"), true).clicked()
                    {
                        clear = true;
                    }
                });
                match &self.share_preview {
                    None => {}
                    Some(Err(e)) => {
                        ui.add_space(theme::S2);
                        widgets::notice(ui, Tone::Bad, |ui| widgets::weak(ui, tr(e.key())));
                    }
                    Some(Ok(p)) => {
                        ui.add_space(theme::S2);
                        if p.other_card {
                            widgets::notice(ui, Tone::Warn, |ui| {
                                widgets::weak(ui, tr("share.other_card"))
                            });
                            ui.add_space(theme::S2);
                        }
                        if p.lines.is_empty() {
                            widgets::weak(ui, tr("share.nothing"));
                        } else {
                            widgets::eyebrow(ui, tr("share.would_change"));
                            for l in p.lines.iter().take(SHOWN) {
                                let (name, from, to) = line_text(l);
                                ui.horizontal_wrapped(|ui| {
                                    ui.label(format!("{name}: {from} \u{2192} {to}"));
                                    if l.picture {
                                        widgets::badge(ui, tr("tier.picture.badge"), Tone::Warn);
                                    }
                                    if l.shaders {
                                        widgets::badge(ui, tr("share.shaders"), Tone::Warn);
                                    }
                                    if l.risky {
                                        widgets::badge(ui, tr("share.risky"), Tone::Bad);
                                    }
                                    if l.not_here {
                                        widgets::badge(ui, tr("share.not_here"), Tone::Neutral);
                                    }
                                });
                            }
                            if p.lines.len() > SHOWN {
                                widgets::small_weak(
                                    ui,
                                    &trf(
                                        "share.more",
                                        &[("n", &(p.lines.len() - SHOWN).to_string())],
                                    ),
                                );
                            }
                            if p.any_shaders() {
                                ui.add_space(theme::S1);
                                widgets::small_weak(ui, tr("share.shaders_note"));
                            }
                            ui.add_space(theme::S2);
                            if widgets::primary_icon(
                                ui,
                                theme::icon::CHECK_CIRCLE,
                                tr("share.apply"),
                                egui::Vec2::new(0.0, theme::H_LARGE),
                                !running,
                            )
                            .clicked()
                            {
                                apply = true;
                            }
                            widgets::small_weak(ui, tr("share.undo_note"));
                        }
                    }
                }
            });
        });
        if copy {
            let code = share::encode(&self.settings, &self.ini, &self.hw());
            ui.ctx().copy_text(code);
            self.info(tr("share.copied").to_string());
        }
        if check {
            let text = self.share_input.clone();
            self.share_preview = Some(
                share::decode(&text)
                    .map(|parsed| share::preview(&parsed, &self.settings, &self.ini, &self.hw())),
            );
        }
        if clear {
            self.share_preview = None;
            self.share_input.clear();
        }
        if apply {
            self.apply_share();
        }
    }

    /// Applies the previewed code: `settings.ini` and the console with the
    /// backup (one Undo), then the options.
    fn apply_share(&mut self) {
        let Some(Ok(p)) = self.share_preview.take() else {
            return;
        };
        let changes = p.ini_changes();
        if self.write_undoable(&changes, p.console(), tr("share.applied")) {
            p.apply_options(&mut self.settings);
            p.apply_profile(&mut self.settings);
            self.share_input.clear();
        } else {
            // Nothing was written (running, or the file failed): keep the preview.
            self.share_preview = Some(Ok(p));
        }
    }
}
