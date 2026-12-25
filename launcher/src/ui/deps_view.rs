//! The Dependencies card (System page): every runtime the program loads,
//! its state, and the two presses that fetch them (Get dependencies,
//! Repair). The work is `tools::deps`; nothing is downloaded before a press.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use eframe::egui::{self, RichText};

use super::App;
use super::shell;
use super::task::Task;
use super::theme::{self, Tone};
use super::widgets;
use crate::fsutil::{Stamp, human_size};
use crate::i18n::{tr, trf};
use crate::tools::deps::{self, ItemCheck, Manifest, Mode, Outcome, State};
use crate::tools::launchlog;

/// What a press gives back: how each item ended, then the files again.
type Done = (Vec<Outcome>, Vec<ItemCheck>);

#[derive(Default)]
pub struct DepsView {
    checks: Option<Vec<ItemCheck>>,
    check: Option<Task<Vec<ItemCheck>>>,
    job: Option<Task<Done>>,
    progress: deps::Shared,
    cancel: Arc<AtomicBool>,
    /// The last press's result per item (`Err`: why it failed).
    last: Vec<Outcome>,
    offline: bool,
}

impl DepsView {
    pub fn busy(&self) -> bool {
        self.job.as_ref().is_some_and(Task::running)
    }
}

impl App {
    /// The kinds of card in this PC that items are only for (DLSS on an
    /// NVIDIA card, AMD's denoiser on an RX 9000).
    fn cards(&self) -> deps::Cards {
        let hw = self.hw.as_ref();
        deps::Cards {
            nvidia: hw.is_some_and(|h| h.gpu_vendor == crate::system::GpuVendor::Nvidia),
            amd_rdna4: hw.is_some_and(|h| h.gpu_family == crate::system::GpuFamily::Rdna4),
        }
    }

    fn deps_bin(&self) -> PathBuf {
        self.engine_path()
            .parent()
            .map(|p| p.to_path_buf())
            .unwrap_or_else(|| self.folders.bin())
    }

    /// Checks the files (hashes only; nothing is fetched).
    pub(super) fn check_deps(&mut self, ctx: &egui::Context) {
        if self.deps.busy() || self.deps.check.as_ref().is_some_and(Task::running) {
            return;
        }
        let bin = self.deps_bin();
        let cards = self.cards();
        self.deps.check = Some(Task::start(ctx, move || {
            let checks = deps::check(Manifest::builtin(), &bin, cards);
            launchlog::info("deps", &format!("checked: {}", deps::summary(&checks)));
            checks
        }));
    }

    pub(super) fn poll_deps(&mut self) {
        if let Some(t) = self.deps.check.as_mut()
            && let Some(checks) = t.poll()
        {
            self.deps.checks = Some(checks);
            self.deps.check = None;
        }
        let Some(done) = self.deps.job.as_mut().and_then(Task::poll) else {
            return;
        };
        self.deps.job = None;
        let (outcomes, checks) = done;
        self.deps.checks = Some(checks);
        let failed = outcomes.iter().filter(|o| o.result.is_err()).count();
        let ok = outcomes.len() - failed;
        if self.deps.cancel.load(Ordering::Relaxed) {
            self.info(tr("deps.cancelled"));
        } else if failed > 0 {
            self.error(trf(
                "deps.done",
                &[("ok", &ok.to_string()), ("failed", &failed.to_string())],
            ));
            self.deps.offline = true;
        } else if outcomes.is_empty() {
            self.info(tr("deps.all_ok"));
        } else {
            self.info(trf(
                "deps.done",
                &[("ok", &ok.to_string()), ("failed", "0")],
            ));
        }
        self.deps.last = outcomes;
    }

    /// A press: checks again, then fetches what `mode` asks for (`only`: one
    /// item, a retry).
    fn press_deps(&mut self, ctx: &egui::Context, mode: Mode, only: Option<String>) {
        if self.deps.busy() {
            return;
        }
        if self.running() {
            self.error(tr("deps.busy_game"));
            return;
        }
        let bin = self.deps_bin();
        let cards = self.cards();
        let progress = deps::Shared::default();
        let cancel = Arc::new(AtomicBool::new(false));
        self.deps.progress = progress.clone();
        self.deps.cancel = cancel.clone();
        self.deps.last.clear();
        // Repaints while the download runs (the task repaints at its end).
        let tick = ctx.clone();
        self.deps.job = Some(Task::start(ctx, move || {
            let manifest = Manifest::builtin();
            let checks = deps::check(manifest, &bin, cards);
            launchlog::info(
                "deps",
                &format!("before {}: {}", mode.word(), deps::summary(&checks)),
            );
            let ids = match only {
                Some(id) => vec![id],
                None => deps::plan(&checks, mode),
            };
            let fetch =
                |url: &str,
                 total: &mut dyn FnMut(u64),
                 sink: &mut dyn FnMut(&[u8]) -> Result<(), String>| {
                    let mut last = std::time::Instant::now();
                    let mut paced = |piece: &[u8]| {
                        if last.elapsed() > Duration::from_millis(100) {
                            last = std::time::Instant::now();
                            tick.request_repaint();
                        }
                        sink(piece)
                    };
                    deps::winhttp_fetch(url, total, &mut paced)
                };
            let job = deps::Job {
                manifest,
                bin: &bin,
                mode,
                progress: &progress,
                cancel: &cancel,
                fetch: &fetch,
                install: &deps::run_installer,
                stamp: Stamp::now().file_stamp(),
            };
            let outcomes = job.run(&checks, &ids);
            let after = deps::check(manifest, &bin, cards);
            launchlog::info(
                "deps",
                &format!("after {}: {}", mode.word(), deps::summary(&after)),
            );
            (outcomes, after)
        }));
    }

    pub(super) fn deps_card(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        if self.deps.checks.is_none() && self.deps.check.is_none() && !self.deps.busy() {
            self.check_deps(&ctx);
        }
        let manifest = Manifest::builtin();
        let busy = self.deps.busy();
        let checking = self.deps.check.as_ref().is_some_and(Task::running);
        let game = self.running();
        let mut press: Option<(Mode, Option<String>)> = None;
        let mut recheck = false;
        let mut copy = None;
        widgets::card(ui, |ui| {
            widgets::head(ui, tr("deps.title"), Some(tr("deps.desc")), |ui| {
                if busy {
                    if widgets::ghost_icon(ui, theme::icon::STOP, tr("deps.cancel"), true).clicked()
                    {
                        self.deps.cancel.store(true, Ordering::Relaxed);
                        launchlog::warn("deps", "cancel pressed");
                    }
                } else {
                    if widgets::secondary_icon(ui, theme::icon::DOWNLOAD, tr("deps.get"), !game)
                        .on_hover_text(tr("deps.get.tip"))
                        .clicked()
                    {
                        press = Some((Mode::Get, None));
                    }
                    if widgets::ghost_icon(ui, theme::icon::BUILD, tr("deps.repair"), !game)
                        .on_hover_text(tr("deps.repair.tip"))
                        .clicked()
                    {
                        press = Some((Mode::Repair, None));
                    }
                    if checking {
                        ui.add(egui::Spinner::new().color(theme::ACCENT));
                    } else if widgets::icon_button(ui, theme::icon::REFRESH, tr("deps.check"))
                        .clicked()
                    {
                        recheck = true;
                    }
                }
            });
            widgets::body(ui, |ui| {
                if busy && let Ok(p) = self.deps.progress.lock() {
                    let fraction = (p.total > 0).then(|| p.done as f32 / p.total as f32);
                    widgets::progress(ui, fraction);
                    let what = if p.file.is_empty() {
                        p.item.clone()
                    } else {
                        format!("{} ({})", p.item, p.file)
                    };
                    widgets::small_weak(
                        ui,
                        &trf(
                            "deps.progress",
                            &[
                                ("item", &what),
                                ("done", &human_size(p.done)),
                                ("total", &human_size(p.total)),
                                ("n", &(p.finished + 1).min(p.items.max(1)).to_string()),
                                ("all", &p.items.to_string()),
                            ],
                        ),
                    );
                    ui.add_space(theme::S2);
                }
                let checks = self.deps.checks.clone().unwrap_or_default();
                for item in &manifest.items {
                    let check = checks.iter().find(|c| c.id == item.id);
                    let outcome = self.deps.last.iter().find(|o| o.id == item.id);
                    let state = match (check, outcome) {
                        (_, Some(o)) if o.result.is_err() => Some(State::Failed),
                        (Some(c), _) => Some(c.state),
                        _ => None,
                    };
                    let (mark, tone) = match state {
                        Some(State::NotNeeded) => (None, Tone::Neutral),
                        Some(State::Ok) | Some(State::Present) => (Some(true), Tone::Good),
                        Some(State::Outdated) => (None, Tone::Warn),
                        Some(State::Missing) | Some(State::Failed) => (Some(false), Tone::Bad),
                        None => (None, Tone::Neutral),
                    };
                    ui.horizontal_wrapped(|ui| {
                        widgets::mark(ui, mark, tone.color());
                        let name = ui.label(&item.name);
                        if let Some(c) = check {
                            let files: Vec<String> = c
                                .files
                                .iter()
                                .map(|f| {
                                    let v = f
                                        .found
                                        .as_deref()
                                        .map(|v| format!(" {v}"))
                                        .unwrap_or_default();
                                    format!("{} {}{v}", f.to, tr(f.state.key()))
                                })
                                .collect();
                            name.on_hover_text(files.join("\n"));
                        }
                        if let Some(s) = state {
                            widgets::badge(ui, tr(s.key()), tone);
                        }
                        ui.label(
                            RichText::new(format!("{} · {}", item.vendor, item.version))
                                .font(theme::regular(theme::T_SMALL))
                                .color(theme::TEXT_3),
                        );
                        if widgets::ghost_icon(ui, theme::icon::OPEN_IN_NEW, tr("deps.page"), true)
                            .on_hover_text(&item.page)
                            .clicked()
                        {
                            shell::open(&item.page);
                        }
                        if state == Some(State::Failed)
                            && !busy
                            && widgets::ghost_icon(
                                ui,
                                theme::icon::REFRESH,
                                tr("deps.retry"),
                                !game,
                            )
                            .clicked()
                        {
                            press = Some((Mode::Get, Some(item.id.clone())));
                        }
                    });
                    if item.system.is_some() && state.is_some_and(|s| s >= State::Outdated) {
                        widgets::small_weak(ui, tr("deps.vc.note"));
                    }
                    if let Some(Err(e)) = outcome.map(|o| &o.result) {
                        ui.label(
                            RichText::new(e)
                                .font(theme::regular(theme::T_SMALL))
                                .color(theme::BAD),
                        );
                    }
                }
                let bin = self.deps_bin();
                for own in &manifest.bring_your_own {
                    let found = own.files.iter().any(|f| deps::target(&bin, f).is_file());
                    ui.horizontal_wrapped(|ui| {
                        widgets::mark(ui, found.then_some(true), Tone::Neutral.color());
                        ui.label(&own.name);
                        widgets::badge(ui, tr("deps.own"), Tone::Neutral);
                        if found {
                            widgets::badge(ui, tr("deps.state.present"), Tone::Good);
                        }
                    });
                    let folder = own
                        .files
                        .first()
                        .and_then(|f| {
                            deps::target(&bin, f)
                                .parent()
                                .map(|p| p.display().to_string())
                        })
                        .unwrap_or_default();
                    widgets::small_weak(ui, &trf("deps.own.note", &[("folder", &folder)]));
                }
                ui.add_space(theme::S2);
                let open = egui::CollapsingHeader::new(tr("deps.offline"))
                    .id_salt("deps-offline")
                    .open(self.deps.offline.then_some(true))
                    .show(ui, |ui| {
                        widgets::small_weak(ui, tr("deps.offline.desc"));
                        let all = self.deps.checks.is_none();
                        let text = deps::offline_text(manifest, &checks, &bin, all);
                        widgets::terminal(ui, |ui| {
                            ui.label(RichText::new(&text).font(theme::mono(theme::T_SMALL)));
                        });
                        if widgets::ghost_icon(ui, theme::icon::COPY, tr("deps.offline.copy"), true)
                            .clicked()
                        {
                            copy = Some(text);
                        }
                    });
                if open.header_response.clicked() {
                    self.deps.offline = false;
                }
            });
        });
        if let Some(text) = copy {
            ctx.copy_text(text);
            self.info(tr("deps.copied"));
        }
        if recheck {
            self.deps.last.clear();
            self.check_deps(&ctx);
        }
        if let Some((mode, only)) = press {
            self.press_deps(&ctx, mode, only);
        }
    }
}
