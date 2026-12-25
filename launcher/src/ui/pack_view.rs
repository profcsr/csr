//! The render pack card (Shaders page, the native program): `render.pack`
//! and the PC program are made on this PC from the player's own game files,
//! by csr's own pack maker (`csr-pack.exe`, our translator) when it is beside
//! the program, else by the offline starter, with progress, the card kind
//! and the pack's key shown; a pack made with another translator, switches
//! or card is stale and offered to be made again. Nothing is downloaded; a
//! stop keeps what was made.
//!
//! Also here: the prepared state of the native program's pipelines
//! (`bin\prepared.id`, see `engine::prepared`), read off the window's thread.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use eframe::egui::{self, Vec2};

use super::App;
use super::task::Task;
use super::theme::{self, Tone};
use super::widgets;
use crate::config::options::OPTIONS;
use crate::engine::Mode;
use crate::engine::native::{self, OurPack, PackState, PackStatus};
use crate::engine::prepared::{self, PrepareEnd, Prepared, Threads};
use crate::engine::session::Priority;
use crate::engine::starter::{self, OurMaking, PackJob, PackRun};
use crate::i18n::{tr, trf};

/// How the last compile-only run ended, with its counts.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct LastPrepare {
    pub end: PrepareEnd,
    pub made: Option<(u64, u64)>,
    pub there: Option<(u64, u64, u64)>,
}

/// The render pack's part of the window.
pub(super) struct PackView {
    pub(super) ctx: egui::Context,
    /// `csr-starter status` (and csr-pack's key), while it runs.
    pub status: Task<Result<PackStatus, String>>,
    /// Its last answer.
    pub state: Option<Result<PackStatus, String>>,
    /// The making, while it runs.
    pub job: Option<PackJob>,
    /// How the last making ended.
    pub last: Option<PackRun>,
    /// The prepared state's look (and a write of `prepared.id`), while it runs.
    pub prepared: Task<(Prepared, Option<String>)>,
    /// Its last answer.
    pub prep: Option<Prepared>,
    /// A write of `prepared.id` that failed.
    pub prep_error: Option<String>,
    looked: Instant,
    /// How many threads compile (and make the pack): chosen per run.
    pub threads: Threads,
    /// A start that waits for the prepared state's look.
    pub start_after: Option<Mode>,
    /// A first start without a list: play once without `prepared.id`.
    pub play_once: bool,
    /// A look has just answered a start that waited for it: it is taken as
    /// it is (no new look, though a file changed meanwhile).
    pub just_looked: bool,
    /// How the last compile-only run ended.
    pub last_end: Option<LastPrepare>,
}

impl PackView {
    pub fn new(ctx: &egui::Context) -> Self {
        Self {
            ctx: ctx.clone(),
            status: Task::idle(),
            state: None,
            job: None,
            last: None,
            prepared: Task::idle(),
            prep: None,
            prep_error: None,
            looked: Instant::now(),
            threads: Threads::default(),
            start_after: None,
            play_once: false,
            just_looked: false,
            last_end: None,
        }
    }

    /// The pack is known to be made for another game build, card kind or
    /// step, or (csr-pack) with another translator, switches or card (one put
    /// there by hand counts as fitting; a missing one is the plan's own error).
    pub fn known_unready(&self) -> bool {
        matches!(&self.state, Some(Ok(s)) if s.pack == PackState::Other)
    }
}

impl App {
    /// The folders the native program's logs and marks may be in: the
    /// launcher's, and its own home's (the build's own scripts log there).
    fn native_log_dirs(&self) -> Vec<PathBuf> {
        let mut out = vec![self.folders.logs()];
        if let Some(h) = native::own_home().map(|h| h.join("logs"))
            && !out.contains(&h)
        {
            out.push(h);
        }
        out
    }

    /// Looks at the prepared state again (off the window's thread).
    pub(super) fn check_prepared(&mut self) {
        if self.pack.prepared.running() {
            return;
        }
        let program = self.engine_path();
        let logs = self.native_log_dirs();
        self.pack.looked = Instant::now();
        self.pack.prepared = Task::start(&self.pack.ctx, move || {
            (prepared::check(&program, &logs), None)
        });
    }

    /// Writes `prepared.id` for the files as they are now, then looks again.
    fn write_prepared(&mut self) {
        let program = self.engine_path();
        let logs = self.native_log_dirs();
        // (A look that runs now would answer for before the write.)
        self.pack.prepared = Task::start(&self.pack.ctx, move || {
            let err = prepared::write_id(&program).err().map(|e| e.to_string());
            (prepared::check(&program, &logs), err)
        });
    }

    /// Every pipeline is compiled again before the next play (a lost device,
    /// or AMD's driver lost its cache).
    pub(super) fn forget_prepared(&mut self, device: bool) {
        let program = self.engine_path();
        match prepared::forget(&program) {
            Ok(()) => self.info(tr(if device {
                "prep.again.device"
            } else {
                "prep.again.cache"
            })),
            Err(e) => self.error(trf("err.generic", &[("err", &e.to_string())])),
        }
        self.pack.prep = None;
        self.check_prepared();
    }

    /// After the native compile-only run: its result, `prepared.id`, and a
    /// play that waited for it.
    pub(super) fn finish_native_prepare(&mut self, end: PrepareEnd, p: &crate::engine::Progress) {
        self.pack.last_end = Some(LastPrepare {
            end,
            made: p.made,
            there: p.there,
        });
        let after = if end.playable() {
            self.play_after_prepare.take()
        } else {
            None
        };
        match end {
            PrepareEnd::Done => {
                self.settings.shaders_key = self.shader_key();
                self.settings.shaders_parts = self.key_parts().encode();
                self.pack.start_after = after;
                self.write_prepared();
            }
            PrepareEnd::FirstStart => {
                self.pack.play_once = after.is_some();
                self.pack.start_after = after;
                self.check_prepared();
            }
            PrepareEnd::DeviceLost => {
                self.play_after_prepare = None;
                self.forget_prepared(true);
                self.error(tr(end.text_key()));
            }
            _ => {
                if self.play_after_prepare.take().is_some() || end != PrepareEnd::Stopped {
                    self.error(tr(end.text_key()));
                }
            }
        }
    }

    /// The translator switches csr-pack keys on: the shader-keyed options'
    /// `LARP_*` variables that are on (it reads only its own).
    fn pack_switches(&self) -> starter::Switches {
        let mut out: Vec<(String, String)> = OPTIONS
            .iter()
            .filter(|o| o.keyed && self.settings.is_on(o.id))
            .flat_map(|o| self.settings.option_vars(o))
            .filter(|(k, _)| k.starts_with("LARP_"))
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        out.sort();
        out.dedup();
        out
    }

    /// Asks the starter (and csr-pack) for the pack's state (off the window's thread).
    pub(super) fn check_pack(&mut self, ctx: &egui::Context) {
        if self.pack.status.running() || self.pack.job.is_some() {
            return;
        }
        let program = self.engine_path();
        let starter = native::starter(&program);
        let packer = native::packer(&program);
        let asked = std::env::var("CSR_PACK_CARD")
            .ok()
            .filter(|v| !v.trim().is_empty());
        let switches = self.pack_switches();
        let game = self.settings.game_folder();
        let folder = program
            .parent()
            .map(|p| p.to_path_buf())
            .unwrap_or_default();
        self.pack.status = Task::start(ctx, move || {
            starter::status_with(
                &starter,
                &game,
                &folder,
                packer.as_deref(),
                asked.as_deref(),
                &switches,
            )
        });
    }

    pub(super) fn poll_pack(&mut self, ctx: &egui::Context) {
        if let Some(s) = self.pack.status.poll() {
            crate::tools::launchlog::pack(&s);
            self.pack.state = Some(s);
        }
        if let Some((p, err)) = self.pack.prepared.poll() {
            self.pack.prep = Some(p);
            if let Some(e) = err {
                self.error(trf("prep.write_failed", &[("err", &e)]));
            }
            if let Some(mode) = self.pack.start_after.take() {
                self.pack.just_looked = true;
                self.start(mode);
                self.pack.just_looked = false;
            }
        }
        // A file changed since the last look (another build copied in, the scripts prepared).
        if !self.running()
            && !self.pack.prepared.running()
            && self.pack.looked.elapsed() >= Duration::from_secs(3)
        {
            self.pack.looked = Instant::now();
            if self.pack.prep.as_ref().is_some_and(Prepared::stale) {
                self.check_prepared();
            }
        }
        let Some(job) = &self.pack.job else {
            return;
        };
        ctx.request_repaint_after(Duration::from_millis(500));
        let run = job.snapshot();
        let Some(end) = run.finished.clone() else {
            return;
        };
        self.pack.job = None;
        self.pack.last = Some(run);
        crate::tools::launchlog::pack_made(end.as_ref().err());
        match end {
            Ok(_) => self.info(tr("rpack.made")),
            Err(why) => self.error(trf("rpack.failed", &[("err", &why)])),
        }
        // A new pack is a new identity: the shaders are prepared again before play.
        self.check_pack(ctx);
    }

    fn make_pack(&mut self, ctx: &egui::Context) {
        if self.running() || self.pack.job.is_some() {
            return;
        }
        if !self.settings.game_ready() {
            return self.error(tr("state.needs_game"));
        }
        let program = self.engine_path();
        let starter = native::starter(&program);
        if !starter.is_file() {
            return self.error(tr("rpack.no_starter"));
        }
        let folder = program
            .parent()
            .map(|p| p.to_path_buf())
            .unwrap_or_default();
        let log = starter::log_path(&self.folders.logs());
        let started = match native::packer(&program) {
            // csr's own maker: it needs the state (card kind, key, game build) first.
            Some(packer) => {
                let s = match &self.pack.state {
                    Some(Ok(s)) => s,
                    Some(Err(why)) => {
                        let why = why.clone();
                        return self.error(trf("rpack.status_failed", &[("err", &why)]));
                    }
                    None => {
                        self.check_pack(ctx);
                        return self.error(tr("rpack.look_first"));
                    }
                };
                let Some(ours) = &s.ours else {
                    self.check_pack(ctx);
                    return self.error(tr("rpack.look_first"));
                };
                let tool = native::tool(&program);
                if !s.program && !tool.is_file() {
                    return self.error(tr("rpack.no_tool"));
                }
                let exe = match self.settings.game_exe_path() {
                    Ok(e) => e,
                    Err(_) => return self.error(tr("state.needs_game")),
                };
                let game = exe.parent().map(|p| p.to_path_buf()).unwrap_or_default();
                let threads = self.pack.threads;
                let making = OurMaking {
                    packer,
                    tool: (!s.program).then_some(tool),
                    exe,
                    game,
                    folder,
                    card: ours.card.clone(),
                    kind: s.kind.clone(),
                    build: s.build.clone(),
                    key: ours.key.clone(),
                    switches: self.pack_switches(),
                    threads: threads.count(prepared::logical()),
                    priority: match threads {
                        Threads::AllButTwo => Priority::BelowNormal,
                        Threads::All => Priority::High,
                    },
                };
                PackJob::ours(&making, &log)
            }
            None => PackJob::start(&starter, &self.settings.game_folder(), &folder, &log),
        };
        match started {
            Ok(job) => {
                self.pack.job = Some(job);
                self.pack.last = None;
                self.banner = None;
            }
            Err(e) => self.error(trf("err.start_failed", &[("err", &e.to_string())])),
        }
        ctx.request_repaint();
    }

    pub(super) fn render_pack_card(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        if self.pack.state.is_none() && !self.pack.status.running() && self.pack.job.is_none() {
            self.check_pack(&ctx);
        }
        if self.pack.prep.is_none() && !self.pack.prepared.running() {
            self.check_prepared();
        }
        let busy = self.running();
        let checking = self.pack.status.running();
        let mut make = false;
        let mut stop = false;
        let mut again = false;
        let mut open_log = false;
        widgets::card(ui, |ui| {
            widgets::head(
                ui,
                tr("rpack.make.title"),
                Some(tr("rpack.make.desc")),
                |ui| {
                    if self.pack.job.is_some() {
                        widgets::badge_icon(
                            ui,
                            theme::icon::SCHEDULE,
                            tr("rpack.making"),
                            Tone::Accent,
                        );
                    } else if checking {
                        ui.add(egui::Spinner::new().color(theme::ACCENT));
                    } else {
                        match &self.pack.state {
                            Some(Ok(s)) if s.ready => {
                                let key = if s.pack == PackState::ByHand {
                                    "rpack.by_hand"
                                } else {
                                    "rpack.ready"
                                };
                                widgets::badge_icon(
                                    ui,
                                    theme::icon::CHECK_CIRCLE,
                                    tr(key),
                                    Tone::Good,
                                );
                            }
                            Some(Ok(_)) => {
                                widgets::badge_icon(
                                    ui,
                                    theme::icon::WARNING,
                                    tr("rpack.needed"),
                                    Tone::Warn,
                                );
                            }
                            Some(Err(_)) => {
                                widgets::badge_icon(
                                    ui,
                                    theme::icon::ERROR,
                                    tr("rpack.unknown"),
                                    Tone::Bad,
                                );
                            }
                            None => {}
                        }
                        if widgets::icon_button(ui, theme::icon::REFRESH, tr("system.again"))
                            .clicked()
                        {
                            again = true;
                        }
                    }
                },
            );
            widgets::body(ui, |ui| {
                if let Some(job) = &self.pack.job {
                    let run = job.snapshot();
                    let frac = run.fraction();
                    let elapsed = job.started.elapsed();
                    let left = frac.and_then(|f| super::shaders_view::time_left(f, elapsed));
                    widgets::stat_tiles(
                        ui,
                        vec![
                            widgets::Stat::new(
                                tr("shaders.done"),
                                frac.map(|f| format!("{:.0}", f * 100.0))
                                    .unwrap_or_else(|| "–".into()),
                                "%",
                            ),
                            widgets::Stat::new(
                                tr("shaders.elapsed"),
                                widgets::duration(elapsed),
                                "",
                            ),
                            widgets::Stat::new(
                                tr("shaders.left"),
                                left.map(widgets::duration).unwrap_or_else(|| "–".into()),
                                "",
                            )
                            .prov(widgets::Prov::Estimated),
                        ],
                        3,
                    );
                    ui.add_space(theme::S1);
                    widgets::progress(ui, frac);
                    let step = if run.total > 0 {
                        trf(
                            "rpack.counts",
                            &[
                                ("done", &run.done.to_string()),
                                ("all", &run.total.to_string()),
                            ],
                        )
                    } else if run.program {
                        tr("rpack.step.reading").to_string()
                    } else {
                        tr("rpack.step.program").to_string()
                    };
                    widgets::small_weak(ui, &step);
                    if let Some(card) = &run.card {
                        widgets::small_weak(ui, &trf("rpack.for", &[("card", card)]));
                    }
                    if widgets::danger_icon(
                        ui,
                        theme::icon::CANCEL,
                        tr("btn.cancel"),
                        Vec2::ZERO,
                        true,
                    )
                    .clicked()
                    {
                        stop = true;
                    }
                    widgets::icon_note(ui, theme::icon::INFO, tr("rpack.resumable"));
                    return;
                }
                match &self.pack.state {
                    Some(Ok(s)) => {
                        widgets::fact(ui, tr("pc.gpu"), |ui| {
                            ui.add(egui::Label::new(&s.card).truncate());
                        });
                        widgets::fact(ui, tr("rpack.maker"), |ui| {
                            let key = if s.ours.is_some() {
                                "rpack.maker.ours"
                            } else {
                                "rpack.maker.starter"
                            };
                            widgets::badge(ui, tr(key), Tone::Neutral);
                        });
                        widgets::fact(ui, tr("rpack.kind"), |ui| {
                            let kind = s.ours.as_ref().map_or(s.kind.as_str(), |o| o.card.as_str());
                            widgets::badge(ui, kind, Tone::Neutral).on_hover_text(tr(
                                if s.ours.is_some() {
                                    "rpack.kind.tip.ours"
                                } else {
                                    "rpack.kind.tip"
                                },
                            ));
                        });
                        if let Some(o) = &s.ours {
                            widgets::fact(ui, tr("rpack.key"), |ui| {
                                let (text, tone) = match &o.file_key {
                                    Some(k) if o.key_fits() => {
                                        (OurPack::short(k).to_string(), Tone::Good)
                                    }
                                    Some(k) => (
                                        trf("rpack.key.stale", &[("key", OurPack::short(k))]),
                                        Tone::Warn,
                                    ),
                                    None => (tr("rpack.key.none").to_string(), Tone::Warn),
                                };
                                widgets::badge(ui, &text, tone).on_hover_text(trf(
                                    "rpack.key.tip",
                                    &[
                                        ("now", &o.key),
                                        ("file", o.file_key.as_deref().unwrap_or("–")),
                                    ],
                                ));
                            });
                        }
                        widgets::fact(ui, tr("rpack.program"), |ui| {
                            let (key, tone) = if s.program {
                                ("tools.engine.found", Tone::Good)
                            } else {
                                ("tools.engine.missing", Tone::Bad)
                            };
                            widgets::badge(ui, tr(key), tone);
                        });
                        widgets::fact(ui, tr("rpack.file"), |ui| {
                            let (key, tone) = match s.pack {
                                PackState::Ready => ("rpack.ready", Tone::Good),
                                PackState::ByHand => ("rpack.by_hand", Tone::Good),
                                PackState::Missing => ("tools.engine.missing", Tone::Bad),
                                PackState::Other => ("rpack.other", Tone::Warn),
                            };
                            widgets::badge(ui, tr(key), tone);
                        });
                    }
                    Some(Err(why)) => {
                        widgets::small_weak(ui, &trf("rpack.status_failed", &[("err", why)]));
                    }
                    None => {}
                }
                if let Some(Ok(s)) = &self.pack.state
                    && s.pack == PackState::Other
                {
                    ui.add_space(theme::S1);
                    widgets::notice(ui, Tone::Warn, |ui| {
                        widgets::weak(
                            ui,
                            tr(match &s.ours {
                                Some(o) if !o.key_fits() => "rpack.stale.key",
                                _ => "rpack.stale.build",
                            }),
                        )
                    });
                }
                if let Some(n) = self
                    .pack
                    .last
                    .as_ref()
                    .filter(|r| matches!(r.finished, Some(Ok(_))))
                    .and_then(|r| r.not_made)
                    .filter(|n| *n > 0)
                {
                    ui.add_space(theme::S1);
                    widgets::small_weak(ui, &trf("rpack.not_made", &[("n", &n.to_string())]));
                }
                if let Some(Err(why)) = self.pack.last.as_ref().and_then(|r| r.finished.as_ref()) {
                    ui.add_space(theme::S1);
                    widgets::notice(ui, Tone::Bad, |ui| {
                        widgets::weak(ui, &trf("rpack.failed", &[("err", why)]))
                    });
                }
                ui.add_space(theme::S2);
                let ready = matches!(&self.pack.state, Some(Ok(s)) if s.ready);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = theme::S2;
                    let label = if ready {
                        tr("rpack.make_again")
                    } else {
                        tr("rpack.make")
                    };
                    let button = if ready {
                        widgets::secondary_icon(ui, theme::icon::SHADERS, label, !busy && !checking)
                    } else {
                        widgets::primary_icon(
                            ui,
                            theme::icon::SHADERS,
                            label,
                            Vec2::new(0.0, theme::H_LARGE),
                            !busy && !checking,
                        )
                    };
                    if button.clicked() {
                        make = true;
                    }
                    if self.pack.last.is_some()
                        && widgets::ghost_icon(
                            ui,
                            theme::icon::FOLDER_OPEN,
                            tr("btn.open_log"),
                            true,
                        )
                        .clicked()
                    {
                        open_log = true;
                    }
                });
                if matches!(&self.pack.state, Some(Ok(s)) if s.ours.is_some()) {
                    self.threads_choice(ui, busy);
                }
                widgets::icon_note(ui, theme::icon::LOCK, tr("rpack.local"));
                widgets::icon_note(ui, theme::icon::SCHEDULE, tr("rpack.time_note"));
            });
        });
        if again {
            self.check_pack(&ctx);
            self.check_prepared();
        }
        if make {
            self.make_pack(&ctx);
        }
        if stop && let Some(job) = &self.pack.job {
            job.stop();
        }
        if open_log {
            super::shell::open_path(&starter::log_path(&self.folders.logs()));
        }
    }

    /// The threads a compile (and a making) runs on: all but two (the PC
    /// stays usable, also to play), or every one at high priority.
    pub(super) fn threads_choice(&mut self, ui: &mut egui::Ui, busy: bool) {
        let n = prepared::logical();
        ui.add_space(theme::S1);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = theme::S1;
            for (t, key) in [
                (Threads::AllButTwo, "prep.threads.some"),
                (Threads::All, "prep.threads.all"),
            ] {
                let label = trf(key, &[("n", &t.count(n).to_string())]);
                let r = widgets::chip(ui, &label, self.pack.threads == t, !busy);
                if r.clicked() {
                    self.pack.threads = t;
                }
                r.on_hover_text(tr(if t == Threads::All {
                    "prep.threads.all.tip"
                } else {
                    "prep.threads.some.tip"
                }));
            }
        });
    }
}
