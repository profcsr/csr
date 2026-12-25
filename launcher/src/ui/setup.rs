//! First-run setup: game folder, this PC and a starting point, shaders.

use std::path::PathBuf;

use eframe::egui::{self, Align, Layout, RichText, Vec2};

use super::task::Task;
use super::theme::{self, Tone};
use super::{App, widgets};
use crate::config::presets::{self, Preset};
use crate::engine::Mode;
use crate::i18n::{tr, trf};

#[derive(Default)]
pub struct Setup {
    step: u8,
    /// The starting point picked on step 2 (Native unless changed).
    preset: Option<Preset>,
    /// The search for the game on this PC (`crate::title::find_installs`).
    search: Option<Task<Vec<PathBuf>>>,
    /// How many installs the last search found (`None` before one ended).
    found: Option<usize>,
}

impl Setup {
    /// Opens on a step (0-2), for reviewing the window.
    pub fn at(step: u8) -> Self {
        Self {
            step: step.min(2),
            ..Self::default()
        }
    }
}

impl App {
    pub(super) fn setup_ui(&mut self, ui: &mut egui::Ui) {
        let step = self.setup.as_ref().map(|s| s.step).unwrap_or(0);
        ui.add_space(theme::S2);
        steps(ui, step);
        ui.add_space(theme::S4);
        widgets::card(ui, |ui| {
            widgets::body(ui, |ui| match step {
                0 => self.setup_game(ui),
                1 => self.setup_pc(ui),
                _ => self.setup_shaders(ui),
            })
        });
    }

    fn setup_game(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new(tr("setup.game.title")).font(theme::bold(theme::T_H1)));
        widgets::weak(ui, tr("setup.game.body"));
        ui.add_space(theme::S3);
        // Without a folder, the usual places are searched once for a build
        // the engine knows; the first one found is taken.
        let root = self.folders.root().to_path_buf();
        let none_chosen = self.settings.game_dir.trim().is_empty();
        let mut search_now = false;
        let mut searching = false;
        let mut found = None;
        if let Some(setup) = self.setup.as_mut() {
            search_now = none_chosen && setup.search.is_none() && setup.found.is_none();
            if let Some(result) = setup.search.as_mut().and_then(Task::poll) {
                setup.search = None;
                setup.found = Some(result.len());
                if (none_chosen || !self.settings.game_ready())
                    && let Some(first) = result.first()
                {
                    self.settings.game_dir = first.display().to_string();
                }
            }
            searching = setup.search.is_some();
            found = setup.found;
        }
        let dir = self.settings.game_dir.clone();
        let valid = !dir.is_empty() && self.settings.game_ready();
        ui.horizontal(|ui| {
            if widgets::secondary_icon(ui, theme::icon::FOLDER_OPEN, tr("setup.choose"), true)
                .clicked()
                && let Some(picked) = rfd::FileDialog::new().pick_folder()
            {
                self.settings.game_dir = picked.display().to_string();
            }
            if widgets::secondary_icon(ui, theme::icon::SEARCH, tr("setup.find"), !searching)
                .clicked()
            {
                search_now = true;
            }
            if !dir.is_empty() {
                ui.add(
                    egui::Label::new(
                        RichText::new(&dir)
                            .font(theme::mono(theme::T_SMALL))
                            .color(theme::TEXT_2),
                    )
                    .truncate(),
                );
            }
        });
        if !dir.is_empty() {
            status(
                ui,
                valid,
                tr(if valid {
                    "setup.found"
                } else {
                    "setup.not_found"
                }),
            );
        }
        if searching {
            widgets::small_weak(ui, tr("setup.searching"));
        } else if found == Some(0) && dir.is_empty() {
            widgets::small_weak(ui, tr("setup.search_none"));
        }
        if search_now
            && !searching
            && let Some(setup) = self.setup.as_mut()
        {
            let ctx = ui.ctx().clone();
            setup.search = Some(Task::start(&ctx, move || {
                crate::title::find_installs(&root)
            }));
        }
        if !self.engine_path().is_file() {
            widgets::small_weak(ui, tr("setup.engine_missing"));
            // A build folder (laid out as a build's own) is taken as it is.
            if widgets::secondary_icon(ui, theme::icon::FOLDER_OPEN, tr("build.pick"), true)
                .on_hover_text(tr("build.pick.tip"))
                .clicked()
                && let Some(folder) = rfd::FileDialog::new().pick_folder()
            {
                self.use_build_folder(&folder);
            }
        }
        ui.add_space(theme::S3);
        nav(ui, false, valid, tr("btn.next"), |next| {
            if next {
                self.set_step(1);
            }
        });
    }

    fn setup_pc(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new(tr("setup.pc.title")).font(theme::bold(theme::T_H1)));
        widgets::weak(ui, tr("setup.pc.body"));
        ui.add_space(theme::S3);
        let Some(hw) = self.hw.clone() else {
            ui.add(egui::Spinner::new().color(theme::ACCENT));
            return;
        };
        let unknown = tr("pc.unknown").to_string();
        widgets::fact(ui, tr("pc.gpu"), |ui| {
            ui.label(hw.gpu_line().unwrap_or_else(|| unknown.clone()));
        });
        widgets::fact(ui, tr("pc.cpu"), |ui| {
            ui.label(hw.cpu_line().unwrap_or_else(|| unknown.clone()));
        });
        widgets::fact(ui, tr("pc.tier"), |ui| {
            ui.label(tr(hw.cpu_tier.label_key()));
        });
        widgets::fact(ui, tr("pc.ram"), |ui| {
            ui.label(
                hw.ram
                    .map(crate::system::gib)
                    .unwrap_or_else(|| unknown.clone()),
            );
        });
        ui.add_space(theme::S3);
        widgets::eyebrow(ui, tr("setup.start_with"));
        let chosen = self
            .setup
            .as_ref()
            .and_then(|s| s.preset)
            .unwrap_or(presets::FIRST_RUN);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = theme::S2;
            for p in [presets::FIRST_RUN, Preset::Recommended] {
                if widgets::chip(ui, tr(p.key()), chosen == p, true).clicked()
                    && let Some(s) = self.setup.as_mut()
                {
                    s.preset = Some(p);
                }
            }
        });
        widgets::small_weak(ui, tr(&format!("{}.desc", chosen.key())));
        let plan = presets::plan(chosen, &hw, &self.ini);
        if chosen != presets::FIRST_RUN {
            for r in &plan.reasons {
                ui.horizontal(|ui| {
                    widgets::mark(ui, Some(true), theme::ACCENT_INK);
                    ui.label(trf(r.what, &[("v", &r.value)]));
                    widgets::help(ui, &trf(r.why, &[("v", &r.detail)]));
                });
            }
        }
        if hw.elevated {
            ui.add_space(theme::S2);
            widgets::notice(ui, Tone::Bad, |ui| {
                widgets::weak(ui, tr("err.elevated"));
            });
        }
        ui.add_space(theme::S3);
        nav(ui, true, true, tr("btn.next"), |next| {
            if next {
                let ini = self.settings_ini();
                if let Err(e) = presets::apply(&plan, &mut self.settings, &ini) {
                    self.error(trf("err.settings_save", &[("err", &e.to_string())]));
                }
                self.reload_ini();
                self.set_step(2);
            } else {
                self.set_step(0);
            }
        });
    }

    fn setup_shaders(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new(tr("setup.shaders.title")).font(theme::bold(theme::T_H1)));
        widgets::weak(ui, tr("setup.shaders.body"));
        ui.add_space(theme::S4);
        let mut choice: Option<bool> = None;
        ui.horizontal(|ui| {
            if widgets::secondary(ui, tr("btn.back"), true).clicked() {
                self.set_step(1);
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if widgets::primary_icon(
                    ui,
                    theme::icon::SHADERS,
                    tr("setup.shaders.now"),
                    Vec2::new(0.0, theme::H_LARGE),
                    true,
                )
                .clicked()
                {
                    choice = Some(true);
                }
                if widgets::secondary(ui, tr("setup.shaders.later"), true).clicked() {
                    choice = Some(false);
                }
            });
        });
        if let Some(prepare) = choice {
            self.settings.setup_done = true;
            self.setup = None;
            self.page = super::Page::Play;
            if prepare {
                self.start(Mode::PrepareShaders);
                self.page = super::Page::Shaders;
            }
        }
    }

    fn set_step(&mut self, step: u8) {
        if let Some(s) = self.setup.as_mut() {
            s.step = step;
        }
    }
}

/// Three marks with the current step drawn long, and "Step n of 3".
fn steps(ui: &mut egui::Ui, step: u8) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        for i in 0..3u8 {
            let w = ui.ctx().animate_value_with_time(
                egui::Id::unique(("setup-step", i)),
                if i == step { 32.0 } else { 8.0 },
                theme::motion(theme::MOTION),
            );
            let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 8.0), egui::Sense::hover());
            let color = if i <= step {
                theme::ACCENT
            } else {
                theme::PRESSED
            };
            ui.painter()
                .rect_filled(rect, egui::CornerRadius::same(theme::PILL), color);
        }
        ui.add_space(theme::S2);
        widgets::eyebrow(ui, &trf("setup.step", &[("n", &(step + 1).to_string())]));
    });
}

fn status(ui: &mut egui::Ui, ok: bool, text: &str) {
    let tone = if ok { Tone::Good } else { Tone::Bad };
    widgets::badge_icon(ui, tone.icon(), text, tone);
}

/// Back (optional) on the left, the main button on the right.
fn nav(ui: &mut egui::Ui, back: bool, can_next: bool, next_label: &str, mut on: impl FnMut(bool)) {
    ui.horizontal(|ui| {
        if back && widgets::secondary(ui, tr("btn.back"), true).clicked() {
            on(false);
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if widgets::primary(ui, next_label, Vec2::new(132.0, theme::H_CONTROL), can_next)
                .clicked()
            {
                on(true);
            }
        });
    });
}
