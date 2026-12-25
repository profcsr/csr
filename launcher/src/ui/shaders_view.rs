//! The Shaders page: prepare ("cook") every known pipeline ahead of play,
//! with progress, time left and cancel, and a clear note when a change of
//! engine or options means the shaders will be prepared again.

use std::time::Duration;

use eframe::egui::{self, Vec2};

use super::theme::{self, Tone};
use super::widgets;
use super::{App, Run};
use crate::config::options::OPTIONS;
use crate::engine::Mode;
use crate::engine::prepared::{self, PrepareEnd, Threads};
use crate::i18n::{tr, trf};

/// Time left from the share done and the time spent, once there is enough
/// to go by (2 %).
pub fn time_left(fraction: f32, elapsed: Duration) -> Option<Duration> {
    if !(0.02..1.0).contains(&fraction) {
        return None;
    }
    let total = elapsed.as_secs_f64() / f64::from(fraction);
    Some(Duration::from_secs_f64(
        (total - elapsed.as_secs_f64()).max(0.0),
    ))
}

impl App {
    pub(super) fn shaders_page(&mut self, ui: &mut egui::Ui) {
        widgets::page_title(
            ui,
            tr("nav.shaders"),
            tr("shaders.title"),
            tr("shaders.sub"),
        );
        // The program's files come first: its pack is made on this PC.
        self.render_pack_card(ui);
        ui.add_space(theme::S4);
        let preparing = matches!(self.run, Some(Run::Prepare));
        let busy = self.running();
        let ready = self.shaders_ready();
        let mut start = false;
        let mut cancel = false;
        widgets::card(ui, |ui| {
            widgets::head(ui, tr("shaders.state"), None, |ui| {
                if preparing {
                    widgets::badge_icon(
                        ui,
                        theme::icon::SCHEDULE,
                        tr("state.preparing"),
                        Tone::Accent,
                    );
                } else if self.pack.prepared.running() {
                    ui.add(egui::Spinner::new().color(theme::ACCENT));
                    widgets::small_weak(ui, tr("prep.checking"));
                } else if ready {
                    widgets::badge_icon(
                        ui,
                        theme::icon::CHECK_CIRCLE,
                        tr("glance.prepared"),
                        Tone::Good,
                    );
                } else {
                    widgets::badge_icon(
                        ui,
                        theme::icon::WARNING,
                        tr("glance.not_prepared"),
                        Tone::Warn,
                    );
                }
            });
            widgets::body(ui, |ui| {
                if let (true, Some(s)) = (preparing, &self.session) {
                    let p = s.progress;
                    let frac = p.fraction();
                    let elapsed = s.elapsed();
                    let left = frac.and_then(|f| time_left(f, elapsed));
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
                    if let Some((made, all)) = p.made {
                        widgets::small_weak(
                            ui,
                            &trf(
                                "shaders.counts",
                                &[("made", &made.to_string()), ("all", &all.to_string())],
                            ),
                        );
                    } else if let (Some(q), Some(r)) = (p.queued, p.remaining) {
                        widgets::small_weak(
                            ui,
                            &trf(
                                "shaders.counts",
                                &[
                                    ("made", &q.saturating_sub(r).to_string()),
                                    ("all", &q.to_string()),
                                ],
                            ),
                        );
                    }
                    if let Some((there, wanted, failed)) = p.there {
                        widgets::small_weak(
                            ui,
                            &trf(
                                "prep.there",
                                &[("there", &there.to_string()), ("all", &wanted.to_string())],
                            ),
                        );
                        if failed > 0 {
                            widgets::small_weak(
                                ui,
                                &trf("prep.cannot", &[("n", &failed.to_string())]),
                            );
                        }
                    }
                    if p.first_start {
                        widgets::small_weak(ui, tr("prep.first_note"));
                    }
                    let n = self.pack.threads.count(prepared::logical()).to_string();
                    widgets::small_weak(
                        ui,
                        &trf(
                            if self.pack.threads == Threads::All {
                                "prep.on_threads.high"
                            } else {
                                "prep.on_threads"
                            },
                            &[("n", &n)],
                        ),
                    );
                    if widgets::danger_icon(
                        ui,
                        theme::icon::CANCEL,
                        tr("prep.stop"),
                        Vec2::ZERO,
                        true,
                    )
                    .clicked()
                    {
                        cancel = true;
                    }
                    widgets::icon_note(ui, theme::icon::INFO, tr("prep.stop_keeps"));
                } else {
                    widgets::weak(
                        ui,
                        tr(if ready {
                            "shaders.ready.body"
                        } else {
                            "shaders.needed.body"
                        }),
                    );
                    if !ready {
                        widgets::small_weak(ui, &self.shaders_why_text());
                    }
                    self.prepared_facts(ui);
                    self.threads_choice(ui, busy);
                    ui.add_space(theme::S2);
                    if widgets::primary_icon(
                        ui,
                        theme::icon::SHADERS,
                        tr("shaders.run"),
                        Vec2::new(0.0, theme::H_LARGE),
                        !busy && self.pack.job.is_none(),
                    )
                    .clicked()
                    {
                        start = true;
                    }
                    widgets::icon_note(ui, theme::icon::SCHEDULE, tr("shaders.time_note"));
                    // csr compiles all before play, so the program's own "play before it is
                    // done" offer never comes up.
                    widgets::icon_note(ui, theme::icon::LOCK, tr("shaders.native_note"));
                }
            });
        });
        ui.add_space(theme::S4);
        widgets::card(ui, |ui| {
            widgets::head(
                ui,
                tr("shaders.what"),
                Some(tr("shaders.what.desc")),
                |_| {},
            );
            widgets::body(ui, |ui| {
                for k in ["shaders.w.native", "shaders.w.driver", "shaders.w.options"] {
                    widgets::check_line(ui, None, theme::TEXT_3, tr(k));
                }
                let keyed: Vec<String> = OPTIONS
                    .iter()
                    .filter(|o| o.keyed && self.settings.is_on(o.id))
                    .map(|o| tr(&o.title_key()).to_string())
                    .collect();
                ui.add_space(theme::S3);
                widgets::eyebrow(ui, tr("shaders.keyed_on"));
                if keyed.is_empty() {
                    widgets::small_weak(ui, tr("shaders.keyed_none"));
                } else {
                    ui.horizontal_wrapped(|ui| {
                        for k in &keyed {
                            widgets::badge_icon(ui, theme::icon::SHADERS, k, Tone::Neutral);
                        }
                    });
                }
            });
        });
        if start {
            self.start(Mode::PrepareShaders);
        }
        // What is compiled is written as it goes: stopping loses nothing.
        if cancel && let Some(s) = &self.session {
            self.stop_requested = true;
            s.kill();
        }
    }
}

impl App {
    /// The native program's prepared state: `prepared.id`, a lost device or
    /// driver cache since, and how the last compile-only run ended.
    fn prepared_facts(&mut self, ui: &mut egui::Ui) {
        ui.add_space(theme::S2);
        if let Some(p) = &self.pack.prep {
            widgets::fact(ui, tr("prep.id"), |ui| {
                let (key, tone) = if p.matches() {
                    ("prep.id.fits", Tone::Good)
                } else if p.was.is_some() {
                    ("prep.id.other", Tone::Warn)
                } else {
                    ("prep.id.none", Tone::Warn)
                };
                widgets::badge(ui, tr(key), tone).on_hover_text(tr("prep.id.tip"));
            });
            if p.device_lost {
                widgets::icon_note(ui, theme::icon::WARNING, tr("prep.lost.device"));
            }
            if p.cache_lost {
                widgets::icon_note(ui, theme::icon::WARNING, tr("prep.lost.cache"));
            }
        }
        if let Some(e) = &self.pack.prep_error {
            widgets::small_weak(ui, &trf("prep.write_failed", &[("err", e)]));
        }
        if let Some(last) = self.pack.last_end {
            ui.add_space(theme::S1);
            let tone = match last.end {
                PrepareEnd::Done | PrepareEnd::FirstStart => Tone::Good,
                PrepareEnd::Stopped => Tone::Neutral,
                _ => Tone::Bad,
            };
            let mut text = tr(last.end.text_key()).to_string();
            if let PrepareEnd::CompilerStopped(Some(code)) = last.end {
                text.push(' ');
                text.push_str(&trf("prep.exit", &[("code", &code.to_string())]));
            }
            if let Some((made, all)) = last.made {
                text.push(' ');
                text.push_str(&trf(
                    "shaders.counts",
                    &[("made", &made.to_string()), ("all", &all.to_string())],
                ));
                text.push('.');
            }
            widgets::notice(ui, tone, |ui| widgets::weak(ui, &text));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn time_left_follows_the_rate() {
        assert_eq!(time_left(0.0, Duration::from_secs(10)), None);
        assert_eq!(time_left(0.01, Duration::from_secs(10)), None);
        assert_eq!(time_left(1.0, Duration::from_secs(10)), None);
        assert_eq!(
            time_left(0.25, Duration::from_secs(60)),
            Some(Duration::from_secs(180))
        );
    }
}
