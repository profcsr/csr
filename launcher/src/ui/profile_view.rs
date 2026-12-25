//! The Play page's profile card (the native program): csr's defaults are the
//! chosen console preset; the player's own daily choices are a profile on
//! top of it, off until he turns it on, each field cleared on its own.

use eframe::egui;

use super::App;
use super::theme::{self, Tone};
use super::widgets;
use crate::config::Choice;
use crate::config::profile::{self, Kind};
use crate::i18n::{tr, trf};

/// The select's entry for "the preset's own value" (nothing set).
const PRESET: &str = "";

impl App {
    pub(super) fn profile_card(&mut self, ui: &mut egui::Ui) {
        let running = self.running();
        let console = tr(self.settings.console.label_key()).to_string();
        let mut use_profile = None;
        let mut sets: Vec<(&'static str, Option<String>)> = Vec::new();
        let mut read_script = false;
        let mut clear = false;
        let mut more_flip = false;
        widgets::card(ui, |ui| {
            widgets::head(
                ui,
                tr("profile.title"),
                Some(&trf("profile.desc", &[("console", &console)])),
                |ui| {
                    if profile::generates_frames(&self.settings.profile) && self.settings.profile_on
                    {
                        widgets::badge_icon(
                            ui,
                            theme::icon::WARNING,
                            &trf("options.relaxes", &[("g", "G3")]),
                            Tone::Warn,
                        )
                        .on_hover_text(tr("profile.fg.tip"));
                    }
                },
            );
            widgets::body(ui, |ui| {
                let labels = [tr("profile.use.preset"), tr("profile.use.mine")];
                ui.add_enabled_ui(!running, |ui| {
                    if let Some(i) = widgets::segmented(
                        ui,
                        &labels,
                        Some(usize::from(self.settings.profile_on)),
                        theme::H_CONTROL,
                    ) {
                        use_profile = Some(i == 1);
                    }
                });
                widgets::small_weak(
                    ui,
                    tr(if self.settings.profile_on {
                        "profile.use.mine.desc"
                    } else {
                        "profile.use.preset.desc"
                    }),
                );
                ui.add_space(theme::S2);
                // The fields only while the profile is used (kept meanwhile);
                // those under "More fields" when it is open or they are set.
                let fields: &[profile::Field] = if self.settings.profile_on {
                    profile::FIELDS
                } else {
                    &[]
                };
                let more = self.profile_more;
                for f in fields
                    .iter()
                    .filter(|f| !f.more || more || self.settings.profile.contains_key(f.var))
                {
                    let current = self.settings.profile.get(f.var).cloned();
                    widgets::divider(ui);
                    let title = tr(&f.title_key()).to_string();
                    match f.kind {
                        Kind::Text => {
                            let shown = current
                                .clone()
                                .unwrap_or_else(|| tr("profile.preset").to_string());
                            widgets::row(ui, &title, &shown, |ui| {
                                if current.is_some()
                                    && widgets::ghost(ui, tr("profile.clear"), !running).clicked()
                                {
                                    sets.push((f.var, None));
                                }
                            });
                        }
                        Kind::Values(_) | Kind::Percent { .. } => {
                            let choices = f.choices();
                            let mut values: Vec<&str> = vec![PRESET];
                            values.extend(choices.iter().map(String::as_str));
                            let now = current.as_deref().unwrap_or(PRESET);
                            widgets::row(ui, &title, "", |ui| {
                                ui.add_enabled_ui(!running, |ui| {
                                    if let Some(v) = widgets::select(ui, f.var, now, &values, |v| {
                                        if v.is_empty() {
                                            tr("profile.preset").to_string()
                                        } else if v == "1" || v == "on" {
                                            tr("glance.on").to_string()
                                        } else if v == "off" {
                                            tr("glance.off").to_string()
                                        } else {
                                            v.to_string()
                                        }
                                    }) {
                                        sets.push((f.var, (!v.is_empty()).then_some(v)));
                                    }
                                });
                            });
                        }
                    }
                }
                ui.add_space(theme::S2);
                ui.horizontal(|ui| {
                    if self.settings.profile_on {
                        let (label, chevron) = if more {
                            (tr("profile.less"), theme::icon::EXPAND_MORE)
                        } else {
                            (tr("profile.more"), theme::icon::CHEVRON_RIGHT)
                        };
                        if widgets::ghost_icon(ui, chevron, label, true).clicked() {
                            more_flip = true;
                        }
                    }
                    if widgets::secondary_icon(
                        ui,
                        theme::icon::FOLDER_OPEN,
                        tr("profile.read_script"),
                        !running,
                    )
                    .on_hover_text(tr("profile.read_script.tip"))
                    .clicked()
                    {
                        read_script = true;
                    }
                    if !self.settings.profile.is_empty()
                        && widgets::ghost(ui, tr("profile.clear_all"), !running).clicked()
                    {
                        clear = true;
                    }
                });
            });
        });
        if let Some(on) = use_profile {
            self.settings.profile_on = on;
        }
        if more_flip {
            self.profile_more = !self.profile_more;
        }
        for (var, v) in sets {
            profile::set(&mut self.settings.profile, var, v.as_deref());
        }
        if clear {
            self.settings.profile.clear();
        }
        if read_script
            && let Some(file) = rfd::FileDialog::new()
                .add_filter("cmd", &["cmd", "bat"])
                .pick_file()
        {
            self.read_profile_script(&file);
        }
    }

    /// Takes a PLAY script's profile lines as the profile (and turns it on).
    pub(super) fn read_profile_script(&mut self, file: &std::path::Path) {
        let text = match std::fs::read(file) {
            Ok(b) => String::from_utf8_lossy(&b).into_owned(),
            Err(e) => return self.error(trf("err.generic", &[("err", &e.to_string())])),
        };
        let (p, skipped) = profile::from_script(&text);
        if p.is_empty() {
            return self.error(tr("profile.read_none"));
        }
        let n = p.len();
        self.settings.profile = p;
        self.settings.profile_on = true;
        self.info(trf(
            "profile.read_done",
            &[("n", &n.to_string()), ("skipped", &skipped.to_string())],
        ));
    }
}
