//! The Options page: the locked base, then the opt-in options by what they
//! cost, then the game's own launcher choices.

use eframe::egui::{self, RichText};

use super::App;
use super::theme::{self, Tone};
use super::widgets;
use crate::config::options::{self, Evidence, OPTIONS, OptionDef, Tier};
use crate::i18n::{tr, trf};

impl App {
    pub(super) fn options_page(&mut self, ui: &mut egui::Ui) {
        widgets::page_title(
            ui,
            tr("nav.options"),
            tr("options.title"),
            tr("options.sub"),
        );
        if self.running() {
            widgets::notice(ui, Tone::Neutral, |ui| {
                widgets::weak(ui, tr("options.next_start"));
            });
            ui.add_space(theme::S4);
        }
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = theme::S3;
            widgets::search_field(ui, &mut self.options_search, tr("search.hint"), 320.0);
            let (label, chevron) = if self.show_advanced {
                (tr("options.hide_advanced"), theme::icon::EXPAND_MORE)
            } else {
                (tr("options.show_advanced"), theme::icon::CHEVRON_RIGHT)
            };
            if widgets::ghost_icon(ui, chevron, label, true).clicked() {
                self.show_advanced = !self.show_advanced;
            }
        });
        ui.add_space(theme::S4);
        let q = self.options_search.trim().to_lowercase();
        let mut shown = 0;
        // The program's picture rows first: its own settings file, the same
        // the in-game menu changes.
        if PICTURE_ROWS
            .iter()
            .any(|k| hit(&q, tr(&format!("gfx.{k}")), tr("opics.title")))
        {
            self.picture_card(ui, &q);
            shown += 1;
        }
        if q.is_empty() {
            if shown > 0 {
                ui.add_space(theme::S4);
            }
            self.base_card(ui);
            shown += 1;
        }
        for tier in Tier::ALL {
            let any = OPTIONS.iter().any(|o| o.tier == tier && self.listed(o, &q));
            if !any {
                continue;
            }
            if shown > 0 {
                ui.add_space(theme::S4);
            }
            shown += 1;
            self.tier_card(ui, tier, &q);
        }
        if GAME_ROWS.iter().any(|(t, d)| hit(&q, tr(t), tr(d))) {
            if shown > 0 {
                ui.add_space(theme::S4);
            }
            shown += 1;
            self.game_card(ui, &q);
        }
        if CONTROLLER_ROWS.iter().any(|(t, d)| hit(&q, tr(t), tr(d))) {
            if shown > 0 {
                ui.add_space(theme::S4);
            }
            shown += 1;
            self.controller_card(ui, &q);
        }
        if super::keys_view::listed(&q) {
            if shown > 0 {
                ui.add_space(theme::S4);
            }
            shown += 1;
            self.keys_card(ui, &q);
        }
        // The program's own rows around the title and its pad sticks (its
        // `settings.ini`, as the Graphics page's rows).
        {
            use crate::config::graphics::{self, Group};
            for group in [Group::Program, Group::Controller] {
                let any = graphics::NATIVE_SETTINGS.iter().any(|s| {
                    s.group == group && (q.is_empty() || super::graphics_view::hit(&q, s))
                });
                if !any {
                    continue;
                }
                if shown > 0 {
                    ui.add_space(theme::S4);
                }
                shown += 1;
                let locked = self.running();
                self.graphics_group(ui, group, locked, &q);
            }
        }
        // The program's SDL pad support (fields of "My profile").
        if SDL_ROWS.iter().any(|(t, d)| hit(&q, tr(t), tr(d))) {
            if shown > 0 {
                ui.add_space(theme::S4);
            }
            shown += 1;
            self.sdl_card(ui, &q);
        }
        if hit(&q, tr("share.title"), tr("share.desc")) {
            if shown > 0 {
                ui.add_space(theme::S4);
            }
            shown += 1;
            self.share_card(ui);
        }
        if shown == 0 {
            widgets::weak(ui, tr("search.none"));
        }
    }

    fn base_card(&mut self, ui: &mut egui::Ui) {
        let mut open = self.open_base;
        widgets::card(ui, |ui| {
            widgets::head(ui, tr("base.title"), Some(tr("base.desc")), |ui| {
                widgets::badge_icon(ui, theme::icon::LOCK, tr("base.locked"), Tone::Good);
            });
            widgets::body(ui, |ui| {
                widgets::eyebrow(ui, tr("base.gates"));
                for g in options::Gate::ALL {
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = theme::S2;
                        widgets::mark(ui, Some(true), theme::GOOD);
                        ui.label(RichText::new(g.name()).font(theme::strong(theme::T_BODY)));
                        widgets::weak(ui, tr(g.key()));
                    });
                }
                ui.add_space(theme::S3);
                widgets::eyebrow(ui, tr("base.picture"));
                for k in ["base.p.upscaler", "base.p.pack", "base.p.rt", "base.p.math"] {
                    widgets::check_line(ui, Some(true), theme::GOOD, tr(k));
                }
                ui.add_space(theme::S2);
                let (label, chevron) = if open {
                    (tr("base.hide_vars"), theme::icon::EXPAND_MORE)
                } else {
                    (tr("base.show_vars"), theme::icon::CHEVRON_RIGHT)
                };
                if widgets::ghost_icon(ui, chevron, label, true).clicked() {
                    open = !open;
                }
                if open {
                    widgets::small_weak(ui, tr("base.vars_desc"));
                    // The base: the preset.
                    let base = [
                        (
                            "HUSTLER_CONSOLE",
                            crate::config::Choice::key(self.settings.console),
                        ),
                        ("HUSTLER_D3D12_DRED", "1"),
                        ("LARP_NO_PLAY_NOW", "1"),
                        ("CSR_OVERLAY", "1"),
                    ];
                    widgets::terminal(ui, |ui| {
                        ui.set_width(ui.available_width());
                        for (k, v) in base {
                            ui.label(
                                RichText::new(format!("{k}={v}"))
                                    .font(theme::mono(theme::T_SMALL))
                                    .color(theme::TEXT_2),
                            );
                        }
                    });
                }
            });
        });
        self.open_base = open;
    }

    /// The option has a row now: the search keeps it, and an advanced one is
    /// asked for, searched or changed.
    fn listed(&self, o: &OptionDef, q: &str) -> bool {
        hit(q, tr(&o.title_key()), tr(&o.desc_key()))
            && (!o.advanced || self.show_advanced || !q.is_empty() || self.settings.is_on(o.id))
    }

    fn tier_card(&mut self, ui: &mut egui::Ui, tier: Tier, q: &str) {
        let hw = self.hw();
        let on = OPTIONS
            .iter()
            .filter(|o| o.tier == tier && self.settings.is_on(o.id))
            .count();
        let mut flips: Vec<(&'static str, bool)> = Vec::new();
        let mut picks: Vec<(&'static str, Option<String>)> = Vec::new();
        widgets::card(ui, |ui| {
            widgets::head(
                ui,
                tr(tier.key()),
                Some(tr(&format!("{}.desc", tier.key()))),
                |ui| {
                    widgets::badge(
                        ui,
                        &trf("options.on_count", &[("n", &on.to_string())]),
                        Tone::Neutral,
                    );
                    let (c, tone) = tier_tone(tier);
                    widgets::badge_icon(ui, c, tr(&format!("{}.badge", tier.key())), tone);
                },
            );
            widgets::body(ui, |ui| {
                let mut first = true;
                for o in OPTIONS
                    .iter()
                    .filter(|o| o.tier == tier && self.listed(o, q))
                {
                    if !first {
                        widgets::divider(ui);
                    }
                    first = false;
                    let available = o.available(&hw);
                    let changed = self.settings.is_on(o.id);
                    let mut value = changed;
                    let choice = self.settings.choice_of(o.id).unwrap_or("default");
                    let title = tr(&o.title_key()).to_string();
                    let mut desc = tr(&o.desc_key()).to_string();
                    if !available {
                        desc = format!("{desc} {}", tr("options.not_here"));
                    }
                    widgets::row_with(
                        ui,
                        &title,
                        &desc,
                        |ui| {
                            if let Some(g) = o.gate {
                                widgets::badge_icon(
                                    ui,
                                    theme::icon::WARNING,
                                    &trf("options.relaxes", &[("g", g.name())]),
                                    Tone::Warn,
                                )
                                .on_hover_text(tr(g.key()));
                            }
                            // A row of the in-game menu too: both change the same line.
                            if let Some(r) = crate::engine::native::row_of_option(o.id) {
                                let menu = match r.file {
                                    crate::config::profile::RowFile::Settings => "options.in_f10",
                                    crate::config::profile::RowFile::Menu => "options.in_f1",
                                };
                                widgets::badge(ui, tr(menu), Tone::Neutral)
                                    .on_hover_text(tr("options.in_menu.tip"));
                            }
                            if o.keyed {
                                widgets::badge_icon(
                                    ui,
                                    theme::icon::SHADERS,
                                    tr("options.keyed"),
                                    Tone::Neutral,
                                )
                                .on_hover_text(tr("options.keyed.tip"));
                            }
                            // Status colours only: an author's own figure is
                            // marked by its icon, not by the accent.
                            let (ev_icon, ev) = match o.evidence {
                                Evidence::Measured => (Some(theme::icon::CHECK), Tone::Good),
                                Evidence::Author => (Some(theme::icon::FACT_CHECK), Tone::Neutral),
                                Evidence::Claimed => (Some(theme::icon::WARNING), Tone::Warn),
                                Evidence::None => (None, Tone::Neutral),
                            };
                            match ev_icon {
                                Some(c) => widgets::badge_icon(ui, c, tr(o.evidence.key()), ev),
                                None => widgets::badge(ui, tr(o.evidence.key()), ev),
                            }
                            .on_hover_text(tr(&format!("{}.tip", o.evidence.key())));
                        },
                        |ui| {
                            ui.add_enabled_ui(available || changed, |ui| {
                                if o.choices.is_empty() {
                                    if widgets::switch(ui, &mut value, &title) {
                                        flips.push((o.id, value));
                                    }
                                } else {
                                    let mut values = vec!["default"];
                                    values.extend(o.choices.iter().map(|(c, _)| *c));
                                    if let Some(v) =
                                        widgets::select(ui, o.id, choice, &values, |v| {
                                            tr(&o.choice_key(v)).to_string()
                                        })
                                    {
                                        picks.push((o.id, (v != "default").then_some(v)));
                                    }
                                }
                            });
                        },
                    );
                }
            });
        });
        // An option the program has as a row of its files is written there at
        // once (and again by the next start).
        let mut rows = Vec::new();
        for (id, on) in flips {
            self.settings.set_option(id, on);
            rows.extend(crate::engine::native::option_row(id, on));
        }
        for (id, v) in picks {
            self.settings.set_choice(id, v.as_deref());
            rows.extend(crate::engine::native::option_choice_row(id, v.as_deref()));
        }
        if !rows.is_empty() {
            let dir = self.folders.title_data(&self.settings.game_folder());
            if let Err(e) = crate::engine::native::write_rows(&dir, &rows) {
                self.error(trf("err.settings_save", &[("err", &e.to_string())]));
            }
        }
    }

    /// The native program's upscaler, frame generation and common picture
    /// rows, read from and written to its `settings.ini` (backup first, one
    /// atomic write). The in-game menu shows and changes the same rows; a
    /// profile that holds one follows the change.
    fn picture_card(&mut self, ui: &mut egui::Ui, q: &str) {
        use crate::config::graphics;
        let locked = self.running();
        let mut writes: Vec<(&'static str, &'static str, String)> = Vec::new();
        let mut open_all = false;
        let hw = self.hw();
        let program = self.engine_path();
        let bin = program
            .parent()
            .map(|p| p.to_path_buf())
            .unwrap_or_default();
        widgets::card(ui, |ui| {
            widgets::head(ui, tr("opics.title"), Some(tr("opics.desc")), |ui| {
                if widgets::ghost_icon(ui, theme::icon::DISPLAY, tr("opics.all"), true).clicked() {
                    open_all = true;
                }
            });
            widgets::body(ui, |ui| {
                if locked {
                    widgets::icon_note(ui, theme::icon::LOCK, tr("opics.locked"));
                    ui.add_space(theme::S1);
                }
                let mut rows = Rows::new(q);
                for key in PICTURE_ROWS {
                    let Some(s) = graphics::NATIVE_SETTINGS
                        .iter()
                        .chain(graphics::SETTINGS)
                        .find(|s| s.key == *key)
                    else {
                        continue;
                    };
                    let title = format!("gfx.{key}");
                    let desc = format!("gfx.{key}.desc");
                    if !rows.show(ui, &title, &desc) {
                        continue;
                    }
                    let current = s.current(&self.ini);
                    let offered = graphics::offered(s, &self.ini);
                    let mut values: Vec<&str> = offered.iter().map(String::as_str).collect();
                    if !values.contains(&current.as_str()) {
                        values.insert(0, current.as_str());
                    }
                    widgets::row(ui, tr(&title), tr(&desc), |ui| {
                        ui.add_enabled_ui(!locked, |ui| {
                            if let Some(v) = widgets::select(ui, s.key, &current, &values, |v| {
                                super::play::value_label(s.key, v)
                            }) {
                                writes.push((s.section, s.key, v));
                            }
                        });
                    });
                    for k in picture_warnings(s.key, &current, &self.ini, &hw, &bin) {
                        widgets::small_weak(ui, tr(k));
                    }
                }
            });
        });
        if open_all {
            self.page = super::Page::Graphics;
        }
        if !writes.is_empty() {
            let w: Vec<(&str, &str, &str)> = writes
                .iter()
                .map(|(a, b, c)| (*a, *b, c.as_str()))
                .collect();
            self.write_ini(&w);
            // A profile that holds the row follows (so the next start does not put it back).
            if self.settings.profile_on {
                for (_, key, v) in &writes {
                    follow_profile(&mut self.settings.profile, key, v);
                }
            }
        }
    }

    fn game_card(&mut self, ui: &mut egui::Ui, q: &str) {
        // The intro row lives in the program's settings file.
        let intro_now = {
            let v = self.ini.value("skip_intro");
            matches!(v.as_str(), "on" | "all") || (v == "default" && self.settings.skip_intro)
        };
        let mut intro_pick = None;
        let alerts = {
            let v = self.ini.value("perf_alerts");
            if PERF_ALERTS.contains(&v.as_str()) {
                v
            } else {
                "off".to_string()
            }
        };
        let mut alerts_pick = None;
        // The native program's photo rows (`settings.ini`; export on and the
        // screenshots' folder by default).
        let mut photos = self.ini.value("photo_export") != "off";
        let mut photos_flip = false;
        let folder = {
            let v = self.ini.value("photo_location");
            if PHOTO_FOLDERS.contains(&v.as_str()) {
                v
            } else {
                PHOTO_FOLDERS[0].to_string()
            }
        };
        let mut folder_pick = None;
        let s = &mut self.settings;
        widgets::card(ui, |ui| {
            widgets::head(ui, tr("game.title"), Some(tr("game.desc")), |_| {});
            widgets::body(ui, |ui| {
                let mut rows = Rows::new(q);
                if rows.show(ui, "set.skip_intro", "set.skip_intro.desc") {
                    widgets::row(ui, tr("set.skip_intro"), tr("set.skip_intro.desc"), |ui| {
                        let mut on = intro_now;
                        if widgets::switch(ui, &mut on, tr("set.skip_intro")) {
                            intro_pick = Some(on);
                        }
                    });
                }
                if rows.show(ui, "set.controls", "set.controls.desc") {
                    widgets::row(ui, tr("set.controls"), tr("set.controls.desc"), |ui| {
                        widgets::choice(ui, "controls", &mut s.controls)
                    });
                }
                if rows.show(ui, "set.overlay", "set.overlay.desc") {
                    widgets::row(ui, tr("set.overlay"), tr("set.overlay.desc"), |ui| {
                        widgets::choice(ui, "overlay", &mut s.overlay)
                    });
                }
                if rows.show(ui, "set.perf_alerts", "set.perf_alerts.desc") {
                    widgets::row(
                        ui,
                        tr("set.perf_alerts"),
                        tr("set.perf_alerts.desc"),
                        |ui| {
                            alerts_pick =
                                widgets::select(ui, "perf_alerts", &alerts, PERF_ALERTS, |v| {
                                    tr(&format!("perf_alerts.{v}")).to_string()
                                });
                        },
                    );
                }
                if rows.show(ui, "set.photo_export", "set.photo_export.desc") {
                    widgets::row(
                        ui,
                        tr("set.photo_export"),
                        tr("set.photo_export.desc"),
                        |ui| {
                            photos_flip = widgets::switch(ui, &mut photos, tr("set.photo_export"));
                        },
                    );
                }
                if rows.show(ui, "set.photo_location", "set.photo_location.desc") {
                    widgets::row(
                        ui,
                        tr("set.photo_location"),
                        tr("set.photo_location.desc"),
                        |ui| {
                            folder_pick = widgets::select(
                                ui,
                                "photo_location",
                                &folder,
                                PHOTO_FOLDERS,
                                |v| tr(&format!("photo_location.{v}")).to_string(),
                            );
                        },
                    );
                }
                if rows.show(ui, "set.measure", "set.measure.desc") {
                    widgets::row(ui, tr("set.measure"), tr("set.measure.desc"), |ui| {
                        widgets::switch(ui, &mut s.measure, tr("set.measure"))
                    });
                }
                if rows.show(ui, "set.backup_saves", "set.backup_saves.desc") {
                    widgets::row(
                        ui,
                        tr("set.backup_saves"),
                        tr("set.backup_saves.desc"),
                        |ui| widgets::switch(ui, &mut s.backup_saves, tr("set.backup_saves")),
                    );
                }
            });
        });
        if let Some(v) = alerts_pick {
            self.write_ini(&[("picture", "perf_alerts", v.as_str())]);
        }
        if photos_flip {
            let v = if photos { "on" } else { "off" };
            self.write_ini(&[("picture", "photo_export", v)]);
        }
        if let Some(v) = folder_pick {
            self.write_ini(&[("picture", "photo_location", v.as_str())]);
        }
        if let Some(on) = intro_pick {
            self.settings.skip_intro = on;
            self.write_ini(&[("picture", "skip_intro", if on { "on" } else { "off" })]);
        }
    }

    /// PlayStation and Xbox pads: the prompts, and the DualSense's own
    /// features (each at the engine's default unless changed here).
    fn controller_card(&mut self, ui: &mut egui::Ui, q: &str) {
        // (The speaker and the police radio are on by default.)
        let mut speaker = self.ini.value("ds_speaker") != "off";
        let mut speaker_flip = false;
        let mut radio = self.ini.value("ds_police_radio") != "off";
        let mut radio_flip = false;
        let gain = {
            let v = self.ini.value("ds_speaker_gain");
            if SPEAKER_GAINS.contains(&v.as_str()) {
                v
            } else {
                "0".to_string()
            }
        };
        let mut gain_pick = None;
        let s = &mut self.settings;
        widgets::card(ui, |ui| {
            widgets::head(ui, tr("ctrl.title"), Some(tr("ctrl.desc")), |_| {});
            widgets::body(ui, |ui| {
                let mut rows = Rows::new(q);
                if rows.show(ui, "set.prompts", "set.prompts.desc") {
                    widgets::row(ui, tr("set.prompts"), tr("set.prompts.desc"), |ui| {
                        widgets::choice(ui, "prompts", &mut s.prompts)
                    });
                }
                if rows.show(ui, "ctrl.triggers", "ctrl.triggers.desc") {
                    widgets::row(ui, tr("ctrl.triggers"), tr("ctrl.triggers.desc"), |ui| {
                        widgets::switch(ui, &mut s.ds_triggers, tr("ctrl.triggers"))
                    });
                }
                if rows.show(ui, "ctrl.haptics", "ctrl.haptics.desc") {
                    widgets::row(ui, tr("ctrl.haptics"), tr("ctrl.haptics.desc"), |ui| {
                        widgets::switch(ui, &mut s.ds_haptics, tr("ctrl.haptics"))
                    });
                }
                if rows.show(ui, "ctrl.ds_speaker", "ctrl.ds_speaker.desc") {
                    widgets::row(
                        ui,
                        tr("ctrl.ds_speaker"),
                        tr("ctrl.ds_speaker.desc"),
                        |ui| {
                            speaker_flip = widgets::switch(ui, &mut speaker, tr("ctrl.ds_speaker"));
                        },
                    );
                }
                if rows.show(ui, "ctrl.ds_speaker_gain", "ctrl.ds_speaker_gain.desc") {
                    widgets::row(
                        ui,
                        tr("ctrl.ds_speaker_gain"),
                        tr("ctrl.ds_speaker_gain.desc"),
                        |ui| {
                            gain_pick =
                                widgets::select(ui, "ds_speaker_gain", &gain, SPEAKER_GAINS, |v| {
                                    format!("{v} dB")
                                });
                        },
                    );
                }
                if rows.show(ui, "ctrl.ds_police_radio", "ctrl.ds_police_radio.desc") {
                    widgets::row(
                        ui,
                        tr("ctrl.ds_police_radio"),
                        tr("ctrl.ds_police_radio.desc"),
                        |ui| {
                            radio_flip =
                                widgets::switch(ui, &mut radio, tr("ctrl.ds_police_radio"));
                        },
                    );
                }
            });
        });
        let word = |on: bool| if on { "on" } else { "off" };
        if speaker_flip {
            self.write_ini(&[("picture", "ds_speaker", word(speaker))]);
        }
        if radio_flip {
            self.write_ini(&[("picture", "ds_police_radio", word(radio))]);
        }
        if let Some(v) = gain_pick {
            self.write_ini(&[("picture", "ds_speaker_gain", v.as_str())]);
        }
    }
}

impl App {
    /// The native program's SDL pad switches: the SDL3 folder and one
    /// mapping line. They are fields of "My profile" (the same values the
    /// Play page and a PLAY script set) and apply while it is on.
    fn sdl_card(&mut self, ui: &mut egui::Ui, q: &str) {
        use crate::config::profile;
        const PATH: &str = "HUSTLER_SDL_PATH";
        const MAP: &str = "SDL_GAMECONTROLLERCONFIG";
        let running = self.running();
        let path = self.settings.profile.get(PATH).cloned();
        let saved_map = self.settings.profile.get(MAP).cloned().unwrap_or_default();
        let mut map = self.sdl_map.take().unwrap_or_else(|| saved_map.clone());
        let mut pick = false;
        let mut sets: Vec<(&str, Option<String>)> = Vec::new();
        widgets::card(ui, |ui| {
            widgets::head(ui, tr("ctrl.sdl.title"), Some(tr("ctrl.sdl.desc")), |_| {});
            widgets::body(ui, |ui| {
                if !self.settings.profile_on {
                    widgets::icon_note(ui, theme::icon::INFO, tr("ctrl.sdl.profile_off"));
                    ui.add_space(theme::S1);
                }
                let mut rows = Rows::new(q);
                if rows.show(ui, "ctrl.sdl_path", "ctrl.sdl_path.desc") {
                    let shown = path
                        .clone()
                        .unwrap_or_else(|| tr("ctrl.sdl_path.none").to_string());
                    widgets::row(ui, tr("ctrl.sdl_path"), tr("ctrl.sdl_path.desc"), |ui| {
                        if path.is_some()
                            && widgets::ghost(ui, tr("profile.clear"), !running).clicked()
                        {
                            sets.push((PATH, None));
                        }
                        if widgets::secondary_icon(
                            ui,
                            theme::icon::FOLDER_OPEN,
                            tr("setup.choose"),
                            !running,
                        )
                        .clicked()
                        {
                            pick = true;
                        }
                    });
                    ui.add(
                        egui::Label::new(
                            RichText::new(shown)
                                .font(theme::mono(theme::T_SMALL))
                                .color(theme::TEXT_2),
                        )
                        .truncate(),
                    );
                }
                if rows.show(ui, "ctrl.sdl_map", "ctrl.sdl_map.desc") {
                    widgets::row(ui, tr("ctrl.sdl_map"), tr("ctrl.sdl_map.desc"), |ui| {
                        if !saved_map.is_empty()
                            && widgets::ghost(ui, tr("profile.clear"), !running).clicked()
                        {
                            sets.push((MAP, None));
                        }
                        let changed = map.trim() != saved_map;
                        if widgets::secondary_icon(
                            ui,
                            theme::icon::CHECK,
                            tr("ctrl.sdl_map.set"),
                            !running && changed && !map.trim().is_empty(),
                        )
                        .clicked()
                        {
                            sets.push((MAP, Some(map.trim().to_string())));
                        }
                    });
                    ui.add_enabled(
                        !running,
                        egui::TextEdit::singleline(&mut map)
                            .hint_text(tr("ctrl.sdl_map.hint"))
                            .font(theme::mono(theme::T_SMALL))
                            .desired_width(f32::INFINITY),
                    );
                }
            });
        });
        let mut keep = Some(map);
        for (var, v) in sets {
            if var == MAP {
                if let Some(v) = &v
                    && profile::field(MAP).and_then(|f| f.accept(v)).is_none()
                {
                    self.error(tr("ctrl.sdl_map.bad"));
                    continue;
                }
                // The box shows the profile's value again.
                keep = None;
            }
            profile::set(&mut self.settings.profile, var, v.as_deref());
        }
        self.sdl_map = keep.filter(|m| {
            m.trim()
                != self
                    .settings
                    .profile
                    .get(MAP)
                    .map(String::as_str)
                    .unwrap_or_default()
        });
        if pick && let Some(dir) = rfd::FileDialog::new().pick_folder() {
            profile::set(
                &mut self.settings.profile,
                PATH,
                Some(&dir.display().to_string()),
            );
        }
    }
}

/// The picture rows of the Options page (the native program's own keys).
const PICTURE_ROWS: &[&str] = &[
    "upscaler",
    "upscaler_mode",
    "frame_generation",
    "frame_generator",
    "frame_rate",
    "resolution",
    "display_mode",
    "ray_tracing",
    "shadow_soft_shadows",
    "motion_blur",
];

/// Warnings under a picture row: frame generation without an upscaler, a
/// multiplier XeSS will not make here, the libraries a choice needs.
fn picture_warnings(
    key: &str,
    current: &str,
    doc: &crate::engine::ini::IniDoc,
    hw: &crate::system::Hardware,
    bin: &std::path::Path,
) -> Vec<&'static str> {
    let mut out = Vec::new();
    let off = |v: &str| matches!(v, "off" | "default");
    if key == "frame_generation" && !off(current) && off(&doc.value("upscaler")) {
        out.push("warn.fg_needs_upscaler");
    }
    if key == "frame_generation"
        && doc.value("frame_generator") == "xess"
        && let Ok(n) = current.trim_end_matches('x').parse::<u32>()
        && n > 2
        && matches!(
            hw.gpu_vendor,
            crate::system::GpuVendor::Amd | crate::system::GpuVendor::Nvidia
        )
    {
        out.push("warn.xess_2x");
    }
    if key == "upscaler"
        && current == "fsr"
        && crate::engine::native::fsr_dir(&bin.join("csr.exe")).is_none()
    {
        out.push("warn.fsr_dlls");
    }
    let xess = bin.join("xess");
    if key == "upscaler" && current == "xess" && !xess.join("libxess.dll").is_file() {
        out.push("warn.xess_dlls");
    }
    if key == "frame_generator"
        && current == "xess"
        && !off(&doc.value("frame_generation"))
        && !(xess.join("libxess_fg.dll").is_file() && xess.join("libxell.dll").is_file())
    {
        out.push("warn.xess_fg_dlls");
    }
    out
}

/// A profile that holds the field of a settings row takes the row's new word.
fn follow_profile(profile: &mut crate::config::profile::Profile, key: &str, word: &str) {
    use crate::config::profile::{self, RowFile};
    let Some(f) = profile::FIELDS.iter().find(|f| {
        f.row
            .is_some_and(|r| r.file == RowFile::Settings && r.key == key)
    }) else {
        return;
    };
    if profile.contains_key(f.var) {
        let v = f.from_row(word);
        profile::set(profile, f.var, v.as_deref());
    }
}

const SDL_ROWS: &[(&str, &str)] = &[
    ("ctrl.sdl_path", "ctrl.sdl_path.desc"),
    ("ctrl.sdl_map", "ctrl.sdl_map.desc"),
];

/// The engine's performance alert levels (`perf_alerts`; a missing key is off).
const PERF_ALERTS: &[&str] = &["off", "important", "all"];

/// The native program's photo folders (`photo_location`; the first is its
/// default: with the screenshots).
const PHOTO_FOLDERS: &[&str] = &["screenshots", "photos", "pictures"];

/// The native program's DualSense speaker levels in dB (`ds_speaker_gain`;
/// `0` is the game's own mix and its default).
const SPEAKER_GAINS: &[&str] = &["-12", "-6", "-3", "0", "+3", "+6"];

const GAME_ROWS: &[(&str, &str)] = &[
    ("set.skip_intro", "set.skip_intro.desc"),
    ("set.controls", "set.controls.desc"),
    ("set.overlay", "set.overlay.desc"),
    ("set.perf_alerts", "set.perf_alerts.desc"),
    ("set.photo_export", "set.photo_export.desc"),
    ("set.photo_location", "set.photo_location.desc"),
    ("set.measure", "set.measure.desc"),
    ("set.backup_saves", "set.backup_saves.desc"),
];

const CONTROLLER_ROWS: &[(&str, &str)] = &[
    ("set.prompts", "set.prompts.desc"),
    ("ctrl.triggers", "ctrl.triggers.desc"),
    ("ctrl.haptics", "ctrl.haptics.desc"),
    ("ctrl.ds_speaker", "ctrl.ds_speaker.desc"),
    ("ctrl.ds_speaker_gain", "ctrl.ds_speaker_gain.desc"),
    ("ctrl.ds_police_radio", "ctrl.ds_police_radio.desc"),
];

/// The search matches a row's title or line (`q` lower-case; empty: all).
fn hit(q: &str, title: &str, desc: &str) -> bool {
    q.is_empty() || title.to_lowercase().contains(q) || desc.to_lowercase().contains(q)
}

/// The rows of a card the search keeps, with a divider between them.
struct Rows<'a> {
    q: &'a str,
    first: bool,
}

impl<'a> Rows<'a> {
    fn new(q: &'a str) -> Self {
        Self { q, first: true }
    }
    fn show(&mut self, ui: &mut egui::Ui, title: &str, desc: &str) -> bool {
        if !hit(self.q, tr(title), tr(desc)) {
            return false;
        }
        if !self.first {
            widgets::divider(ui);
        }
        self.first = false;
        true
    }
}

/// A tier's badge: its icon and status colour (picture changes are told
/// apart by the icon; the accent stays for actions and selection).
fn tier_tone(t: Tier) -> (char, Tone) {
    match t {
        Tier::SafeTuning => (theme::icon::CHECK_CIRCLE, Tone::Good),
        Tier::ChangesPicture => (theme::icon::DISPLAY, Tone::Neutral),
        Tier::RelaxesGate => (theme::icon::WARNING, Tone::Warn),
        Tier::Experimental => (theme::icon::SCIENCE, Tone::Bad),
        Tier::Diagnostics => (theme::icon::FACT_CHECK, Tone::Neutral),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::profile;
    use crate::engine::ini::IniDoc;

    /// The words of the native program's rows this page writes, as its
    /// settings table has them (`perf_alerts`,
    /// `photo_location`, `ds_speaker_gain`; the switches are `off`/`on`).
    #[test]
    fn the_native_rows_take_the_programs_words() {
        assert_eq!(PERF_ALERTS, ["off", "important", "all"]);
        assert_eq!(PHOTO_FOLDERS, ["screenshots", "photos", "pictures"]);
        assert_eq!(SPEAKER_GAINS, ["-12", "-6", "-3", "0", "+3", "+6"]);
        for (t, d) in GAME_ROWS.iter().chain(CONTROLLER_ROWS) {
            assert_ne!(crate::i18n::tr(t), *t, "{t}");
            assert_ne!(crate::i18n::tr(d), *d, "{d}");
        }
        for v in PHOTO_FOLDERS {
            let k = format!("photo_location.{v}");
            assert_ne!(crate::i18n::tr(&k), k);
        }
    }

    #[test]
    fn a_row_changed_here_moves_the_profile_that_holds_it() {
        let mut p = profile::Profile::new();
        profile::set(&mut p, "HUSTLER_FRAME_GENERATION", Some("2x"));
        follow_profile(&mut p, "frame_generation", "off");
        assert!(!profile::generates_frames(&p));
        follow_profile(&mut p, "upscaler", "xess");
        assert!(
            !p.contains_key("HUSTLER_UPSCALER"),
            "not held: the file keeps it"
        );
        profile::set(&mut p, "HUSTLER_UPSCALER", Some("fsr"));
        follow_profile(&mut p, "upscaler", "xess");
        assert_eq!(p.get("HUSTLER_UPSCALER").map(String::as_str), Some("xess"));
    }

    #[test]
    fn picture_rows_warn_of_what_they_need() {
        let bin = crate::fsutil::test_dir("opics-warn");
        let amd = crate::system::Hardware {
            gpu_vendor: crate::system::GpuVendor::Amd,
            ..Default::default()
        };
        let doc = IniDoc::parse("[picture]\nupscaler = off\nframe_generator = xess\n");
        let w = picture_warnings("frame_generation", "3x", &doc, &amd, &bin);
        assert!(w.contains(&"warn.fg_needs_upscaler") && w.contains(&"warn.xess_2x"));
        assert!(picture_warnings("frame_generation", "off", &doc, &amd, &bin).is_empty());
        assert_eq!(
            picture_warnings("upscaler", "xess", &doc, &amd, &bin),
            ["warn.xess_dlls"]
        );
        let on = IniDoc::parse("[picture]\nframe_generation = 2x\n");
        assert_eq!(
            picture_warnings("frame_generator", "xess", &on, &amd, &bin),
            ["warn.xess_fg_dlls"]
        );
        for k in PICTURE_ROWS {
            assert!(
                crate::config::graphics::NATIVE_SETTINGS
                    .iter()
                    .chain(crate::config::graphics::SETTINGS)
                    .any(|s| s.key == *k),
                "{k}"
            );
        }
    }
}
