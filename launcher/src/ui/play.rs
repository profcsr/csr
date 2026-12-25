//! The Play page: what csr will start and whether it is ready, the preset
//! chips, "At a glance", and the last session's numbers with where each
//! comes from.

use eframe::egui::{self, Align, Layout, RichText, Vec2};

use super::theme::{self, Tone};
use super::widgets::{self, Prov};
use super::{App, Dialog, Report, Run};
use crate::config::graphics;
use crate::config::options::{Gate, OPTIONS, Tier};
use crate::config::presets::{self, Preset};
use crate::config::{Choice, Console};
use crate::engine::{Mode, PlanError};
use crate::i18n::{tr, trf};

impl App {
    pub(super) fn play_page(&mut self, ui: &mut egui::Ui) {
        self.safe_mode_notice(ui);
        self.rebar_notice(ui);
        self.headline(ui);
        ui.add_space(theme::S4);
        self.preset_card(ui);
        ui.add_space(theme::S4);
        self.profile_card(ui);
        ui.add_space(theme::S4);
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing.x = theme::S4;
            ui.columns(2, |cols| {
                self.glance_card(&mut cols[0]);
                self.session_card(&mut cols[1]);
            });
        });
    }

    /// The state in one word, its tone, and the reason when not ready.
    fn state(&self) -> (&'static str, Tone, Option<&'static str>) {
        if let Some(run) = &self.run {
            let key = match run {
                Run::Prepare => "state.preparing",
                Run::Play | Run::ConsoleTest { .. } => "state.running",
            };
            return (key, Tone::Good, None);
        }
        match crate::engine::plan(&self.settings, &self.folders, Mode::Play, self.pc()) {
            Err(PlanError::NoGameFolder | PlanError::GameExeMissing) => {
                ("state.needs_game", Tone::Bad, Some("state.needs_game.why"))
            }
            Err(PlanError::NativeMissing) => {
                ("state.needs_engine", Tone::Bad, Some("err.native_missing"))
            }
            Err(PlanError::PackMissing) => {
                ("state.needs_engine", Tone::Bad, Some("err.pack_missing"))
            }
            Err(PlanError::Elevated) => ("state.elevated", Tone::Bad, Some("err.elevated")),
            Err(PlanError::StrayDll(_)) => {
                ("state.stray_dll", Tone::Bad, Some("state.stray_dll.why"))
            }
            Ok(_) if !self.shaders_ready() => (
                "state.needs_shaders",
                Tone::Warn,
                Some("state.needs_shaders.why"),
            ),
            Ok(_) => ("state.ready", Tone::Good, None),
        }
    }

    /// Whether the processor writes the card's memory in place (Resizable
    /// BAR / Smart Access Memory): the native program's own word from its
    /// last session's log, else what the launcher asked of the card.
    pub(super) fn card_writes(&self) -> Option<bool> {
        self.report
            .as_ref()
            .and_then(|r| r.summary.card_writes)
            .or_else(|| self.hw.as_ref().and_then(|h| h.card_writes))
    }

    /// When it is off, how to turn it on. Play is not blocked: the native
    /// program runs without it, slower (its memory for the card is then
    /// ordinary memory the card reads over PCIe).
    fn rebar_notice(&mut self, ui: &mut egui::Ui) {
        if self.card_writes() != Some(false) || self.running() {
            return;
        }
        let vendor = self.hw().gpu_vendor;
        let name = tr(crate::system::rebar_name_key(vendor));
        widgets::notice(ui, Tone::Warn, |ui| {
            widgets::title(ui, &trf("rebar.off.title", &[("name", name)]));
            widgets::weak(ui, tr(crate::system::rebar_howto_key(vendor)));
        });
        ui.add_space(theme::S4);
    }

    fn safe_mode_notice(&mut self, ui: &mut egui::Ui) {
        use crate::engine::safenote::Reason;
        let note = self.safe_note.clone();
        if (!self.settings.last_crash && note.is_none()) || self.running() {
            return;
        }
        let title = match note.as_ref().map(|n| n.reason) {
            Some(Reason::NoFrames) => "safe.title.hang",
            Some(Reason::DeviceLost) => "safe.title.lost",
            _ => "safe.title",
        };
        let mut safe = false;
        let mut dismiss = false;
        widgets::notice(ui, Tone::Warn, |ui| {
            widgets::title(ui, tr(title));
            widgets::weak(ui, tr("safe.body"));
            ui.add_space(theme::S2);
            ui.horizontal(|ui| {
                if self.settings.any_risky()
                    && widgets::secondary_icon(ui, theme::icon::PLAY, tr("safe.play"), true)
                        .clicked()
                {
                    safe = true;
                }
                if widgets::ghost(ui, tr("btn.dismiss"), true).clicked() {
                    dismiss = true;
                }
            });
        });
        ui.add_space(theme::S4);
        if dismiss {
            self.settings.last_crash = false;
            self.clear_safe_note();
        }
        if safe {
            // The offer is used up by this start (one start only).
            self.clear_safe_note();
            self.start(Mode::SafePlay);
        }
    }

    fn headline(&mut self, ui: &mut egui::Ui) {
        let (state, tone, why) = self.state();
        let hw = self.hw();
        let exe = self.engine_path();
        // The CPU tier build of the library that will be copied in, if any.
        let tier = crate::engine::native::tier_library(&exe, self.pc().cpu).map(|t| t.1);
        let exe_name = exe
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let running = self.running();
        let mut play = false;
        let mut stop = false;
        let mut console = None;
        let mut choose_game = false;
        let mut choose_build = false;
        let mut shortcut = false;
        widgets::card(ui, |ui| {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                // Left: the state in one word, why, and what will run.
                let left_w = (ui.available_width() - 248.0 - theme::S5).max(240.0);
                ui.allocate_ui_with_layout(
                    Vec2::new(left_w, 0.0),
                    Layout::top_down(Align::Min),
                    |ui| {
                        ui.set_width(left_w);
                        ui.spacing_mut().item_spacing.y = theme::S2;
                        widgets::eyebrow(
                            ui,
                            &format!("csr {} · {}", env!("CARGO_PKG_VERSION"), tr("play.eyebrow")),
                        );
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = theme::S3;
                            // The dot's room first; painted after the headline, centred on its
                            // line (the headline is taller than a plain row).
                            let slot = widgets::dot_slot(ui);
                            // Wraps on a narrow window instead of widening the card.
                            let line = ui
                                .add(
                                    egui::Label::new(
                                        RichText::new(tr(state))
                                            .font(theme::display(theme::T_DISPLAY)),
                                    )
                                    .wrap(),
                                )
                                .rect;
                            widgets::paint_dot(
                                ui,
                                egui::pos2(slot.center().x, line.center().y),
                                tone.color(),
                            );
                        });
                        if let Some(w) = why {
                            if state == "state.needs_shaders" {
                                widgets::weak(ui, &self.shaders_why_text());
                            } else {
                                widgets::weak(ui, tr(w));
                            }
                        }
                        if state == "state.needs_engine"
                            && widgets::secondary_icon(
                                ui,
                                theme::icon::FOLDER_OPEN,
                                tr("build.pick"),
                                true,
                            )
                            .on_hover_text(tr("build.pick.tip"))
                            .clicked()
                        {
                            choose_build = true;
                        }
                        if state == "state.needs_game"
                            && widgets::secondary_icon(
                                ui,
                                theme::icon::FOLDER_OPEN,
                                tr("game.folder.change"),
                                true,
                            )
                            .clicked()
                        {
                            choose_game = true;
                        }
                        ui.add_space(theme::S2);
                        let unknown = tr("pc.unknown");
                        let engine_name = if exe.is_file() {
                            exe_name.as_str()
                        } else {
                            tr("tools.engine.missing")
                        };
                        widgets::list_row(
                            ui,
                            Some((theme::icon::BOLT, theme::TEXT_2)),
                            engine_name,
                            tr("play.engine"),
                            |ui| {
                                if let Some(t) = tier {
                                    widgets::badge(ui, tr(t.label_key()), Tone::Neutral)
                                        .on_hover_text(tr("play.engine.tier_tip"));
                                }
                            },
                        );
                        widgets::list_row(
                            ui,
                            Some((theme::icon::GPU, theme::TEXT_2)),
                            &hw.gpu_line().unwrap_or_else(|| unknown.to_string()),
                            tr("pc.gpu"),
                            |_| {},
                        );
                        widgets::list_row(
                            ui,
                            Some((theme::icon::MEMORY, theme::TEXT_2)),
                            &hw.cpu_line().unwrap_or_else(|| unknown.to_string()),
                            tr("pc.cpu"),
                            |_| {},
                        );
                    },
                );
                ui.add_space(theme::S5);
                // Right: the one main action and the console choice.
                ui.vertical(|ui| {
                    ui.set_width(248.0);
                    ui.spacing_mut().item_spacing.y = theme::S2;
                    if running {
                        if widgets::danger(
                            ui,
                            tr("play.stop"),
                            Vec2::new(248.0, theme::H_LARGE + 8.0),
                            true,
                        )
                        .clicked()
                        {
                            stop = true;
                        }
                    } else {
                        let ready = !matches!(tone, Tone::Bad);
                        if widgets::primary_icon(
                            ui,
                            theme::icon::PLAY,
                            tr("play.button"),
                            Vec2::new(248.0, theme::H_LARGE + 8.0),
                            ready,
                        )
                        .clicked()
                        {
                            play = true;
                        }
                    }
                    ui.add_space(theme::S2);
                    widgets::eyebrow(ui, tr("console.label"));
                    let labels: Vec<&str> =
                        Console::ALL.iter().map(|c| tr(c.label_key())).collect();
                    let index = Console::ALL
                        .iter()
                        .position(|&c| c == self.settings.console);
                    ui.add_enabled_ui(!running, |ui| {
                        if let Some(i) = widgets::segmented(ui, &labels, index, theme::H_CONTROL) {
                            console = Some(Console::ALL[i]);
                        }
                    });
                    widgets::small_weak(ui, tr("console.desc"));
                    ui.add_space(theme::S1);
                    if widgets::ghost_icon(
                        ui,
                        theme::icon::COMPUTER,
                        tr("quick.shortcut"),
                        !self.shortcut.running(),
                    )
                    .on_hover_text(tr("quick.shortcut.tip"))
                    .clicked()
                    {
                        shortcut = true;
                    }
                });
            });
        });
        if shortcut {
            self.make_shortcut(ui.ctx());
        }
        if let Some(c) = console {
            self.settings.console = c;
        }
        if choose_game && let Some(picked) = rfd::FileDialog::new().pick_folder() {
            self.settings.game_dir = picked.display().to_string();
        }
        if choose_build && let Some(folder) = rfd::FileDialog::new().pick_folder() {
            self.use_build_folder(&folder);
            self.refresh_checks();
        }
        if play {
            self.start(Mode::Play);
        }
        if stop {
            self.dialog = Some(Dialog::StopEngine);
        }
    }

    fn preset_card(&mut self, ui: &mut egui::Ui) {
        let hw = self.hw();
        let current = presets::current(&self.settings, &self.ini, &hw);
        let mut picked: Option<Preset> = None;
        let mut undo = false;
        let can_undo = self.undo.is_some() && !self.running();
        let short = presets::max_detail_short(&hw, &self.ini);
        let rows = crate::config::suggest::rows(
            &crate::config::suggest::Ctx {
                hw: &hw,
                settings: &self.settings,
                doc: &self.ini,
            },
            &self.settings.hidden_suggestions,
        );
        let mut clicked = super::suggest_view::Clicked::default();
        let running = self.running();
        let mut show_all = self.suggest_all;
        widgets::card(ui, |ui| {
            widgets::head(ui, tr("play.preset"), Some(tr("play.preset.desc")), |ui| {
                if can_undo
                    && widgets::ghost_icon(ui, theme::icon::UNDO, tr("preset.undo"), true).clicked()
                {
                    undo = true;
                }
            });
            widgets::body(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(theme::S2, theme::S2);
                    for p in Preset::ALL {
                        if widgets::chip(ui, tr(p.key()), current == Some(p), !self.running())
                            .clicked()
                        {
                            picked = Some(p);
                        }
                    }
                    widgets::chip(ui, tr("preset.custom"), current.is_none(), false)
                        .on_disabled_hover_text(tr("preset.custom.desc"));
                });
                // Maximum Quality: changes the picture, untested in this engine, and short of memory on small cards.
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = theme::S2;
                    widgets::badge_icon(
                        ui,
                        theme::icon::SCIENCE,
                        &format!(
                            "{} · {}",
                            tr("preset.max_detail"),
                            tr("preset.experimental")
                        ),
                        Tone::Neutral,
                    )
                    .on_hover_text(tr("preset.max_detail.untested"));
                    widgets::badge(ui, tr("tier.picture.badge"), Tone::Warn);
                    if short {
                        widgets::badge_icon(
                            ui,
                            theme::icon::WARNING,
                            tr("preset.max_detail.warn"),
                            Tone::Warn,
                        );
                    }
                });
                let desc = match current {
                    Some(p) => tr(&format!("{}.desc", p.key())).to_string(),
                    None => tr("preset.custom.desc").to_string(),
                };
                widgets::small_weak(ui, &desc);
                if current == Some(Preset::MaxDetail) {
                    widgets::small_weak(ui, tr("preset.max_detail.untested"));
                }
                clicked = super::suggest_view::section(ui, &rows, &hw, &mut show_all, !running);
            });
        });
        self.suggest_all = show_all;
        if let Some(id) = clicked.hide {
            self.settings.hidden_suggestions.insert(id.to_string());
        }
        if let Some(rule) = clicked.turn_on {
            self.apply_suggestion(rule);
        }
        if undo {
            self.undo_last();
        }
        if let Some(p) = picked {
            let plan = presets::plan(p, &hw, &self.ini);
            if p == Preset::Native {
                self.apply_preset(&plan);
            } else {
                self.dialog = Some(Dialog::ApplyPreset(p, plan));
            }
        }
    }

    /// G6: the next start is the declared console preset, with no
    /// picture-changing row, option or profile.
    pub(super) fn start_is_preset(&self) -> bool {
        crate::config::start_is_preset(&self.settings, &self.ini)
    }

    fn glance_card(&mut self, ui: &mut egui::Ui) {
        let picture = graphics::picture_changes(&self.ini);
        let count = |t: Tier| self.settings.on_in(t).len();
        let mut relaxed: Vec<Gate> = OPTIONS
            .iter()
            .filter(|o| self.settings.is_on(o.id))
            .filter_map(|o| o.gate)
            .collect();
        // G6: the start is the declared console preset, with no picture-changing option.
        if !self.start_is_preset() && !relaxed.contains(&Gate::G6) {
            relaxed.push(Gate::G6);
        }
        let ready = self.shaders_ready();
        let upscaler = self.ini.value("upscaler");
        let fg = self.ini.value("frame_generation");
        let mut open_options = false;
        widgets::card(ui, |ui| {
            widgets::head(ui, tr("glance.title"), Some(tr("glance.desc")), |ui| {
                if widgets::ghost_icon(ui, theme::icon::TUNE, tr("glance.change"), true).clicked() {
                    open_options = true;
                }
            });
            widgets::body(ui, |ui| {
                widgets::fact(ui, tr("glance.picture"), |ui| {
                    if picture.is_empty() {
                        widgets::badge(ui, tr("glance.native"), Tone::Good);
                    } else {
                        let list: Vec<String> = picture
                            .iter()
                            .map(|(k, v)| {
                                format!("{}: {}", tr(&format!("gfx.{k}")), value_label(k, v))
                            })
                            .collect();
                        widgets::badge(
                            ui,
                            &trf("glance.changes", &[("n", &picture.len().to_string())]),
                            Tone::Warn,
                        )
                        .on_hover_text(list.join("\n"));
                    }
                });
                widgets::fact(ui, tr("glance.gates"), |ui| {
                    if relaxed.is_empty() {
                        widgets::badge(ui, tr("glance.gates_all"), Tone::Good);
                    } else {
                        let names: Vec<&str> = relaxed.iter().map(|g| g.name()).collect();
                        widgets::badge(
                            ui,
                            &trf("glance.gates_relaxed", &[("g", &names.join(", "))]),
                            Tone::Warn,
                        );
                    }
                });
                widgets::fact(ui, tr("glance.upscaler"), |ui| {
                    ui.label(value_label("upscaler", &upscaler));
                });
                widgets::fact(ui, tr("glance.fg"), |ui| {
                    ui.label(value_label("frame_generation", &fg));
                });
                widgets::fact(ui, tr("glance.tuning"), |ui| {
                    ui.label(count(Tier::SafeTuning).to_string());
                });
                widgets::fact(ui, tr("glance.picture_opts"), |ui| {
                    ui.label(self.settings.picture_options_on().len().to_string());
                });
                widgets::fact(ui, tr("glance.shortcuts"), |ui| {
                    let n = count(Tier::Experimental);
                    if n == 0 {
                        ui.label("0");
                    } else {
                        widgets::badge_icon(ui, theme::icon::WARNING, &n.to_string(), Tone::Bad);
                    }
                });
                let n = count(Tier::Diagnostics);
                if n > 0 {
                    widgets::fact(ui, tr("glance.diagnostics"), |ui| {
                        widgets::badge(ui, &n.to_string(), Tone::Neutral);
                    });
                }
                let vendor = self.hw().gpu_vendor;
                let name = tr(crate::system::rebar_name_key(vendor));
                widgets::fact(ui, name, |ui| match self.card_writes() {
                    Some(true) => {
                        widgets::badge(ui, tr("glance.on"), Tone::Good);
                    }
                    Some(false) => {
                        widgets::badge_icon(ui, theme::icon::WARNING, tr("glance.off"), Tone::Bad)
                            .on_hover_text(tr(crate::system::rebar_howto_key(vendor)));
                    }
                    None => {
                        widgets::badge(ui, "?", Tone::Neutral).on_hover_text(tr("rebar.unknown"));
                    }
                });
                widgets::fact(ui, tr("glance.shaders"), |ui| {
                    if ready {
                        widgets::badge(ui, tr("glance.prepared"), Tone::Good);
                    } else {
                        widgets::badge(ui, tr("glance.not_prepared"), Tone::Warn)
                            .on_hover_text(self.shaders_why_text());
                    }
                });
                self.playtime_fact(ui);
                widgets::fact(ui, tr("glance.backup"), |ui| {
                    ui.label(tr(if self.settings.backup_saves {
                        "glance.on"
                    } else {
                        "glance.off"
                    }));
                });
            });
        });
        if open_options {
            self.page = super::Page::Options;
        }
    }

    /// Makes the desktop shortcut that plays the chosen player profile
    /// without the window (`csr.exe --play <profile>`).
    fn make_shortcut(&mut self, ctx: &egui::Context) {
        use crate::tools::shortcut;
        let Some(desktop) = shortcut::desktop() else {
            return self.error(tr("quick.shortcut.no_desktop"));
        };
        let Ok(target) = std::env::current_exe() else {
            return self.error(tr("quick.shortcut.no_desktop"));
        };
        let player = self.settings.player_id().to_string();
        let dir = self.folders.title_data(&self.settings.game_folder());
        let name = crate::saves::players(&dir)
            .into_iter()
            .find(|p| p.id == player)
            .map(|p| p.name)
            .unwrap_or_default();
        let file = shortcut::file_name(&player, &name);
        let link = desktop.join(&file);
        let root = self.folders.root().to_path_buf();
        self.shortcut = super::task::Task::start(ctx, move || {
            shortcut::create(&link, &target, &shortcut::arguments(&player), &root)
                .map(|()| file)
                .map_err(|e| e.to_string())
        });
    }

    /// Time played: this player profile's and, with more than one, all of
    /// them (each by name on hover).
    fn playtime_fact(&self, ui: &mut egui::Ui) {
        use crate::tools::playtime::text;
        let player = self.settings.player_id();
        let total = self.playtime.total();
        let mine = self.playtime.of(player);
        let others = self.playtime.all().any(|(p, _)| p != player);
        widgets::fact(ui, tr("glance.played"), |ui| {
            let shown = if others {
                trf(
                    "glance.played.both",
                    &[("this", &text(mine)), ("all", &text(total))],
                )
            } else {
                text(total)
            };
            let r = ui.label(shown);
            if others {
                let dir = self.folders.title_data(&self.settings.game_folder());
                r.on_hover_ui(|ui| {
                    let names = crate::saves::players(&dir);
                    for (id, secs) in self.playtime.all() {
                        let name = names
                            .iter()
                            .find(|p| p.id == id)
                            .map_or(id, |p| p.name.as_str());
                        ui.label(format!("{name}: {}", text(secs)));
                    }
                });
            }
        });
    }

    fn session_card(&mut self, ui: &mut egui::Ui) {
        let mut close = false;
        let mut open_log = false;
        let mut console = false;
        let ctx = ui.ctx().clone();
        widgets::card(ui, |ui| {
            let has = self.report.is_some();
            widgets::head(ui, tr("summary.title"), Some(tr("summary.desc")), |ui| {
                if has && widgets::close_button(ui).clicked() {
                    close = true;
                }
                if widgets::icon_button(ui, theme::icon::TERMINAL, tr("nav.console")).clicked() {
                    console = true;
                }
                if has
                    && widgets::icon_button(ui, theme::icon::DESCRIPTION, tr("btn.open_log"))
                        .clicked()
                {
                    open_log = true;
                }
            });
            widgets::body(ui, |ui| match &self.report {
                Some(r) => report_body(ui, r),
                None => {
                    widgets::weak(ui, tr("summary.none"));
                }
            });
        });
        if close {
            self.report = None;
        }
        if open_log && let Some(r) = &self.report {
            super::shell::open_path(&r.log);
        }
        if console {
            self.open_page(super::Page::Console, &ctx);
        }
    }
}

/// A settings value as shown: `off` of the upscaler is the game's own, a
/// missing value is the engine's default.
pub(super) fn value_label(key: &str, value: &str) -> String {
    match (key, value) {
        ("upscaler", "off") => tr("gfx.upscaler.off").to_string(),
        ("upscaler", "default") => tr("gfx.upscaler.engine_default").to_string(),
        ("upscaler" | "frame_generator", "xess") => "XeSS".to_string(),
        ("frame_generator", "ditto") => "DittoSR".to_string(),
        ("frame_generator", v) => v.to_uppercase(),
        (_, "default") => tr("gfx.value.default").to_string(),
        (_, "off") => tr("glance.off").to_string(),
        (_, "on") => tr("glance.on").to_string(),
        ("upscaler", v) => v.to_uppercase(),
        (_, v) => v.to_string(),
    }
}

/// A report tile: `key`'s name, `value` with `places` decimals.
fn stat<'a>(
    key: &'a str,
    value: Option<f64>,
    places: usize,
    unit: &'a str,
    prov: Prov,
) -> widgets::Stat<'a> {
    widgets::Stat::new(tr(key), widgets::num(value, places), unit).prov(prov)
}

/// An icon and a line of text that wraps inside the card's width.
fn status_line(ui: &mut egui::Ui, tone: Tone, text: &str) {
    ui.horizontal_wrapped(|ui| {
        widgets::icon(ui, tone.icon(), theme::ICON, tone.color());
        ui.add(egui::Label::new(RichText::new(text).color(tone.color())).wrap());
    });
}

fn report_body(ui: &mut egui::Ui, r: &Report) {
    let sum = &r.summary;
    if r.mode == Mode::PrepareShaders {
        let ok = r.exit == Some(0) && !r.stopped;
        let (text, tone) = if ok {
            (
                trf(
                    "summary.preload_done",
                    &[("time", &widgets::duration(r.duration))],
                ),
                Tone::Good,
            )
        } else {
            let code = r.exit.map(|c| c.to_string()).unwrap_or_else(|| "-".into());
            (trf("summary.preload_failed", &[("code", &code)]), Tone::Bad)
        };
        status_line(ui, tone, &text);
        return;
    }
    let (outcome, tone) = if sum.device_removed {
        (tr("summary.device_removed").to_string(), Tone::Bad)
    } else if sum.panicked {
        (tr("summary.panicked").to_string(), Tone::Bad)
    } else if r.stopped {
        (tr("summary.stopped").to_string(), Tone::Neutral)
    } else {
        match r.exit {
            Some(0) => (tr("summary.ok").to_string(), Tone::Good),
            Some(c) => (
                trf("summary.exit_code", &[("code", &c.to_string())]),
                Tone::Bad,
            ),
            None => (tr("summary.earlier").to_string(), Tone::Neutral),
        }
    };
    ui.horizontal_wrapped(|ui| {
        widgets::badge_icon(ui, tone.icon(), &outcome, tone);
        if r.duration > std::time::Duration::ZERO {
            widgets::icon(ui, theme::icon::TIMER, 18.0, theme::TEXT_3);
            ui.label(RichText::new(widgets::duration(r.duration)).color(theme::TEXT_2));
        }
    });
    if let Some(line) = &sum.crash_line {
        ui.add(
            egui::Label::new(
                RichText::new(line)
                    .font(theme::mono(12.0))
                    .color(theme::TEXT_3),
            )
            .wrap(),
        );
    }
    // The crash report's known cause, in its own words (English).
    if let Some((cause, helps)) = &sum.known {
        ui.add(
            egui::Label::new(
                RichText::new(trf("summary.known", &[("cause", cause)])).color(theme::TEXT_2),
            )
            .wrap(),
        );
        ui.add(
            egui::Label::new(
                RichText::new(trf("summary.helps", &[("helps", helps)])).color(theme::TEXT_2),
            )
            .wrap(),
        );
    }
    ui.add_space(theme::S2);
    // Measured: every frame from the frame-time file. Counted: every frame
    // in the program's 5-second figures (rate and longest frame exact; the
    // 99th percentile and 1% low from the windows' own, estimated).
    // Otherwise not measured.
    let mut tiles = match &r.frames {
        Some(s) => vec![
            stat("metric.avg", Some(s.avg_fps), 1, "fps", Prov::Measured),
            stat("metric.low1", Some(s.low1_fps), 1, "fps", Prov::Measured),
            stat("metric.p99", Some(s.p99_ms), 1, "ms", Prov::Measured),
            stat(
                "metric.longest",
                Some(s.longest_ms),
                0,
                "ms",
                Prov::Measured,
            ),
        ],
        None if sum.windows > 0 => {
            let (avg, avg_prov) = match sum.counted_fps() {
                Some(f) => (Some(f), Prov::Counted),
                None => (sum.avg_fps.map(f64::from), Prov::Estimated),
            };
            vec![
                stat("metric.avg", avg, 1, "fps", avg_prov),
                stat(
                    "metric.low1",
                    sum.low1_fps.map(f64::from),
                    1,
                    "fps",
                    Prov::Estimated,
                ),
                stat(
                    "metric.p99",
                    sum.p99_ms.map(f64::from),
                    1,
                    "ms",
                    Prov::Estimated,
                ),
                stat(
                    "metric.longest",
                    sum.longest_ms.map(f64::from),
                    0,
                    "ms",
                    Prov::Counted,
                ),
            ]
        }
        None => ["metric.avg", "metric.low1", "metric.p99", "metric.longest"]
            .iter()
            .zip(["fps", "fps", "ms", "ms"])
            .map(|(k, u)| stat(k, None, 1, u, Prov::NotMeasured))
            .collect(),
    };
    // With frame generation: the pictures shown a second, from its receipts.
    if r.frames.is_none()
        && let Some(f) = sum.shown_fps()
    {
        tiles.push(stat("metric.shown", Some(f), 1, "fps", Prov::Estimated));
    }
    widgets::stat_tiles(ui, tiles, 2);
    ui.add_space(theme::S2);
    widgets::fact(ui, tr("summary.removed"), |ui| {
        if sum.device_removed {
            widgets::badge(ui, tr("summary.yes"), Tone::Bad);
        } else {
            widgets::badge(ui, tr("summary.no"), Tone::Good);
        }
    });
    // The native program's own receipts: its gates line and frame generation's.
    if let Some(g) = sum.all_gates() {
        widgets::fact(ui, tr("summary.gates"), |ui| {
            if g.iter().all(|n| *n == 0) {
                widgets::badge(ui, tr("summary.gates.held"), Tone::Good);
            } else {
                let text = gates_text(&g);
                widgets::badge(ui, &text, Tone::Warn).on_hover_text(tr("summary.gates.tip"));
            }
        });
    }
    if let Some(fg) = sum.fg.filter(|f| f.generated > 0 || f.dropped > 0) {
        widgets::fact(ui, tr("summary.fg"), |ui| {
            let text = trf(
                "summary.fg.value",
                &[
                    ("real", &fg.real.to_string()),
                    ("generated", &fg.generated.to_string()),
                    ("dropped", &fg.dropped.to_string()),
                ],
            );
            let tone = if fg.dropped > 0 {
                Tone::Warn
            } else {
                Tone::Neutral
            };
            widgets::badge(ui, &text, tone).on_hover_text(tr("summary.fg.tip"));
        });
    }
    // The most card memory the game had, against Windows' budget then.
    if let Some((most, budget, over, _)) = sum.card_memory {
        widgets::fact(ui, tr("summary.vram"), |ui| {
            let gb = |mib: u64| format!("{:.1}", mib as f64 / 1024.0);
            let text = trf(
                "summary.vram.value",
                &[("most", &gb(most)), ("budget", &gb(budget))],
            );
            let tone = if over > 0 { Tone::Warn } else { Tone::Good };
            widgets::badge(ui, &text, tone).on_hover_text(tr("summary.vram.tip"));
        });
    }
    if sum.developer_mode {
        status_line(ui, Tone::Warn, tr("summary.devmode"));
    }
    if sum.card_writes == Some(false) {
        status_line(ui, Tone::Warn, tr("summary.rebar_off"));
    }
    if sum.windows == 0 && r.frames.is_none() {
        widgets::small_weak(ui, tr("summary.no_data"));
    }
}

/// Gate counts as `G1 n · G2 n · …`.
pub(crate) fn gates_text(g: &[u64]) -> String {
    g.iter()
        .enumerate()
        .map(|(i, n)| format!("G{} {n}", i + 1))
        .collect::<Vec<_>>()
        .join(" · ")
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_long_status_line_wraps_inside_its_width() {
        use crate::ui::theme::Tone;
        let ctx = eframe::egui::Context::default();
        crate::ui::theme::install_fonts(&ctx);
        crate::ui::theme::install_style(&ctx);
        let mut used = 0.0;
        // The first pass loads the fonts.
        ctx.run_ui(Default::default(), |_| {})
            .textures_delta
            .clear();
        let mut out = ctx.run_ui(Default::default(), |ui| {
            ui.scope(|ui| {
                ui.set_max_width(300.0);
                super::status_line(
                    ui,
                    Tone::Bad,
                    "Shader preparation ended early, code -1. See the log for what the engine said before it stopped.",
                );
                used = ui.min_rect().width();
            });
        });
        out.textures_delta.clear();
        assert!(used <= 300.5, "{used}");
    }

    #[test]
    fn values_read_as_words() {
        crate::i18n::set_lang(crate::i18n::Lang::En);
        assert_eq!(super::value_label("upscaler", "fsr"), "FSR");
        assert_eq!(super::value_label("draw_scale", "80%"), "80%");
        assert_ne!(super::value_label("upscaler", "off"), "off");
    }
}
