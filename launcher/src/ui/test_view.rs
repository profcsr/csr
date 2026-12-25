//! The Test run page: the program's own fair benchmark (started from its
//! F10 menu) and the console test run, with its latest result against the
//! previous run and against a run with every option off, and the history.

use eframe::egui::{self, RichText};

use super::theme::{self, Tone};
use super::widgets::{self, Cell};
use super::{App, Run};
use crate::bench::history::{self, TestKind};
use crate::config::{Choice, Console};
use crate::i18n::{tr, trf};

impl App {
    pub(super) fn test_page(&mut self, ui: &mut egui::Ui) {
        widgets::page_title(ui, tr("nav.test"), tr("test.title"), tr("test.sub"));
        self.running_test(ui);
        // The program's own fair benchmark, started from its F10 menu.
        self.native_fair_card(ui);
        ui.add_space(theme::S4);
        self.console_card(ui);
        ui.add_space(theme::S4);
        self.history_card(ui);
    }

    fn running_test(&mut self, ui: &mut egui::Ui) {
        let Some(s) = &self.session else {
            return;
        };
        let text = match &self.run {
            Some(Run::ConsoleTest { .. }) => tr("test.console.running").to_string(),
            _ => return,
        };
        let elapsed = widgets::duration(s.elapsed());
        widgets::notice(ui, Tone::Accent, |ui| {
            ui.horizontal(|ui| {
                ui.add(egui::Spinner::new().size(14.0).color(theme::ACCENT));
                ui.label(
                    RichText::new(format!("{text} · {elapsed}")).font(theme::medium(theme::T_BODY)),
                );
            });
            widgets::small_weak(ui, tr("test.hands_off"));
        });
        ui.add_space(theme::S4);
    }

    /// The native program's fair benchmark (Series S or Series X profile,
    /// one press in its F10 menu): how to start it, and its last result.
    fn native_fair_card(&mut self, ui: &mut egui::Ui) {
        let player = self
            .folders
            .player_data(&self.settings.game_folder(), self.settings.player_id());
        let last = crate::bench::builtin::native_fair(&player);
        widgets::card(ui, |ui| {
            widgets::head(
                ui,
                tr("test.nfair.title"),
                Some(tr("test.nfair.desc")),
                |ui| {
                    widgets::badge_icon(
                        ui,
                        theme::icon::TIMER,
                        tr("test.builtin.badge"),
                        Tone::Neutral,
                    );
                },
            );
            widgets::body(ui, |ui| {
                for k in ["test.nfair.f1", "test.nfair.f2"] {
                    widgets::check_line(ui, Some(true), theme::TEXT_3, tr(k));
                }
                ui.add_space(theme::S2);
                match &last {
                    Some((r, _)) => {
                        widgets::eyebrow(ui, &trf("test.nfair.last", &[("c", &r.console)]));
                        widgets::weak(
                            ui,
                            &trf(
                                "test.nfair.numbers",
                                &[
                                    ("fps", &format!("{:.1}", r.fps)),
                                    ("p99", &format!("{:.1}", r.p99_ms)),
                                    ("worst", &format!("{:.1}", r.longest_ms)),
                                ],
                            ),
                        );
                    }
                    None => {
                        widgets::small_weak(ui, tr("test.no_runs"));
                    }
                }
            });
        });
    }

    /// Two buttons: a normal play session with one console's own settings
    /// and a 60 fps cap, for this run only.
    fn console_card(&mut self, ui: &mut egui::Ui) {
        let busy = self.running();
        let mut ask = None;
        widgets::card(ui, |ui| {
            widgets::head(
                ui,
                tr("test.console.title"),
                Some(tr("test.console.desc")),
                |_| {},
            );
            widgets::body(ui, |ui| {
                widgets::small_weak(ui, tr("test.console.hint"));
                ui.add_space(theme::S2);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(theme::S2, theme::S2);
                    for c in [Console::SeriesS, Console::SeriesX] {
                        let label = trf("test.console.run", &[("c", tr(c.label_key()))]);
                        if widgets::secondary_icon(ui, theme::icon::PLAY, &label, !busy).clicked() {
                            ask = Some(c);
                        }
                    }
                });
                ui.add_space(theme::S3);
                self.results(ui, TestKind::Console);
            });
        });
        if let Some(c) = ask {
            self.start_console_test(c);
        }
    }

    /// The newest run of a test against the one before and against the
    /// newest run with every option off.
    fn results(&self, ui: &mut egui::Ui, kind: TestKind) {
        let runs = self.history.of(kind);
        let Some(now) = runs.last() else {
            widgets::small_weak(ui, tr("test.no_runs"));
            return;
        };
        let prev = self.history.previous(kind);
        let base = self.history.baseline(kind);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = theme::S2;
            widgets::eyebrow(ui, &trf("test.latest", &[("when", &now.when)]));
            widgets::provenance(ui, widgets::Prov::Measured);
            if now.baseline {
                widgets::badge(ui, tr("test.was_all_off"), Tone::Neutral);
            } else {
                widgets::badge(
                    ui,
                    &trf("options.on_count", &[("n", &now.options.len().to_string())]),
                    Tone::Neutral,
                );
            }
        });
        let vs_prev = history::diff(&now.metrics, prev.map(|r| &r.metrics));
        let vs_base = history::diff(&now.metrics, base.map(|r| &r.metrics));
        let rows: Vec<Vec<Cell>> = vs_prev
            .iter()
            .zip(&vs_base)
            .filter(|(a, _)| a.now.is_some())
            .map(|(a, b)| {
                let tone = |d: &history::Diff| match d.better {
                    Some(true) => theme::GOOD,
                    Some(false) => theme::BAD,
                    None => theme::TEXT_2,
                };
                let dec = 1;
                vec![
                    Cell::text(format!("{} ({})", tr(a.key), a.unit)),
                    Cell::num(widgets::num(a.now, dec)),
                    Cell::num(widgets::num(a.then, dec)).color(theme::TEXT_2),
                    Cell::num(widgets::delta(a.delta, dec)).color(tone(a)),
                    Cell::num(widgets::num(b.then, dec)).color(theme::TEXT_2),
                    Cell::num(widgets::delta(b.delta, dec)).color(tone(b)),
                ]
            })
            .collect();
        widgets::table(
            ui,
            &[
                tr("test.col.metric"),
                tr("test.col.now"),
                tr("test.col.prev"),
                tr("test.col.diff"),
                tr("test.col.off"),
                tr("test.col.diff"),
            ],
            92.0,
            rows,
        );
        if let Some(g) = now.metrics.gates {
            ui.add_space(theme::S1);
            let clean = g.iter().all(|&n| n == 0);
            ui.horizontal(|ui| {
                widgets::eyebrow(ui, tr("test.gates"));
                widgets::badge_icon(
                    ui,
                    if clean {
                        theme::icon::VERIFIED
                    } else {
                        theme::icon::WARNING
                    },
                    &super::play::gates_text(&g),
                    if clean { Tone::Good } else { Tone::Warn },
                );
            });
        }
    }

    fn history_card(&mut self, ui: &mut egui::Ui) {
        widgets::card(ui, |ui| {
            widgets::head(
                ui,
                tr("test.history"),
                Some(tr("test.history.desc")),
                |_| {},
            );
            widgets::body(ui, |ui| {
                let runs: Vec<&history::Run> = self.history.runs.iter().rev().take(10).collect();
                if runs.is_empty() {
                    widgets::small_weak(ui, tr("test.no_runs"));
                    return;
                }
                let rows = runs
                    .into_iter()
                    .map(|r| {
                        let kind = match r.kind {
                            TestKind::Console => tr("test.kind.console"),
                        };
                        let opts = if r.baseline {
                            tr("test.was_all_off").to_string()
                        } else {
                            trf("options.on_count", &[("n", &r.options.len().to_string())])
                        };
                        vec![
                            Cell::text(format!("{} · {kind}", r.when)),
                            Cell::num(opts).color(theme::TEXT_2),
                            Cell::num(widgets::num(r.metrics.avg_fps, 1)),
                            Cell::num(widgets::num(r.metrics.low1_fps, 1)),
                            Cell::num(widgets::num(r.metrics.p99_ms, 1)),
                        ]
                    })
                    .collect();
                widgets::table(
                    ui,
                    &[
                        tr("test.col.run"),
                        tr("test.col.options"),
                        tr("metric.avg"),
                        tr("metric.low1"),
                        tr("metric.p99"),
                    ],
                    104.0,
                    rows,
                );
            });
        });
    }
}
