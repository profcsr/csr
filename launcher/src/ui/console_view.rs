//! The Console page: a live tail of the engine's log. A ring buffer of
//! the newest lines, a list that draws only the rows on screen, a filter,
//! warnings and errors highlighted, copy (with user and PC names masked)
//! and the log folder. It reads only while this page is open. The
//! launcher's own log (`tools::launchlog`) shows here too, with "Copy for
//! help" (its last lines, masked).

use std::path::PathBuf;
use std::time::{Duration, Instant};

use eframe::egui::{self, RichText};

use super::theme::{self, Tone};
use super::widgets;
use super::{App, shell};
use crate::engine::Session;
use crate::engine::tail::{Level, LogTail};
use crate::i18n::{tr, trf};
use crate::paths::Layout;
use crate::tools::{launchlog, logs};

/// Lines kept: enough for a long session, a few MB at most.
pub const KEEP_LINES: usize = 5000;

pub struct ConsoleView {
    tail: LogTail,
    path: Option<PathBuf>,
    filter: String,
    level: Level,
    follow: bool,
    last_read: Option<Instant>,
    /// The launcher's own log is shown (not the engine's).
    launcher: bool,
}

impl Default for ConsoleView {
    fn default() -> Self {
        Self::new()
    }
}

impl ConsoleView {
    pub fn new() -> Self {
        Self {
            tail: LogTail::new(KEEP_LINES),
            path: None,
            filter: String::new(),
            level: Level::Other,
            follow: true,
            last_read: None,
            launcher: false,
        }
    }

    /// Shows this file from its start (a new session's log).
    pub fn follow_file(&mut self, path: PathBuf) {
        self.launcher = false;
        self.tail.clear();
        self.path = Some(path);
        self.last_read = None;
    }

    /// The page was opened: the running session's log, else what was shown
    /// before, else the last play log.
    pub fn open(&mut self, folders: &Layout, session: Option<&Session>) {
        if self.launcher {
            return;
        }
        match (session, &self.path) {
            (Some(s), Some(p)) if *p == s.log => {}
            (Some(s), _) => self.follow_file(s.log.clone()),
            (None, Some(_)) => {}
            (None, None) => self.follow_file(folders.logs().join("play.log")),
        }
    }

    /// Reads what is new, at most twice a second.
    pub fn poll(&mut self, ctx: &egui::Context, running: bool) {
        let Some(path) = &self.path else {
            return;
        };
        if self
            .last_read
            .is_none_or(|t| t.elapsed() >= Duration::from_millis(450))
        {
            let _ = self.tail.read_more(path);
            self.last_read = Some(Instant::now());
        }
        if running {
            ctx.request_repaint_after(Duration::from_millis(500));
        }
    }
}

impl App {
    pub(super) fn console_page(&mut self, ui: &mut egui::Ui) {
        widgets::page_title(
            ui,
            tr("nav.console"),
            tr("console.title"),
            tr("console.sub"),
        );
        let matches = self
            .console
            .tail
            .matching(&self.console.filter, self.console.level);
        let mut copy = false;
        let mut open = false;
        let mut switch = false;
        let mut help = false;
        // Two rows, each wrapping on a narrow window: the filters, then the actions
        // (one row overlapped its buttons at the window's minimum width).
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(theme::S2, theme::S2);
            widgets::search_field(ui, &mut self.console.filter, tr("console.filter"), 220.0);
            let levels = [Level::Other, Level::Warn, Level::Error];
            let labels = [
                tr("console.all"),
                tr("console.warnings"),
                tr("console.errors"),
            ];
            let index = levels.iter().position(|&l| l == self.console.level);
            ui.allocate_ui(egui::Vec2::new(300.0, theme::H_CONTROL), |ui| {
                ui.set_width(300.0);
                if let Some(i) = widgets::segmented(ui, &labels, index, theme::H_CONTROL) {
                    self.console.level = levels[i];
                }
            });
        });
        ui.add_space(theme::S1);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(theme::S2, theme::S2);
            let other = if self.console.launcher {
                tr("console.show_engine")
            } else {
                tr("console.show_launcher")
            };
            if widgets::ghost_icon(ui, theme::icon::DESCRIPTION, other, true).clicked() {
                switch = true;
            }
            if widgets::ghost_icon(ui, theme::icon::HELP, tr("console.help"), true)
                .on_hover_text(tr("console.help.tip"))
                .clicked()
            {
                help = true;
            }
            if widgets::ghost_icon(
                ui,
                theme::icon::COPY,
                tr("console.copy"),
                !matches.is_empty(),
            )
            .clicked()
            {
                copy = true;
            }
            if widgets::icon_button(ui, theme::icon::FOLDER_OPEN, tr("btn.open_folder")).clicked() {
                open = true;
            }
        });
        ui.add_space(theme::S1);
        ui.horizontal(|ui| {
            widgets::icon(ui, theme::icon::DESCRIPTION, 16.0, theme::TEXT_3);
            let file = self
                .console
                .path
                .as_ref()
                .and_then(|p| p.file_name())
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            widgets::small_weak(
                ui,
                &trf(
                    "console.status",
                    &[
                        ("file", &file),
                        ("shown", &matches.len().to_string()),
                        ("kept", &self.console.tail.len().to_string()),
                    ],
                ),
            );
            if self.console.tail.dropped() > 0 {
                widgets::badge(
                    ui,
                    &trf(
                        "console.dropped",
                        &[("n", &self.console.tail.dropped().to_string())],
                    ),
                    Tone::Neutral,
                );
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    RichText::new(tr("console.follow"))
                        .font(theme::medium(theme::T_BODY))
                        .color(theme::TEXT_2),
                );
                let mut follow = self.console.follow;
                if widgets::switch(ui, &mut follow, tr("console.follow")) {
                    self.console.follow = follow;
                }
            });
        });
        ui.add_space(theme::S2);
        widgets::terminal(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.set_min_height(ui.available_height());
            if matches.is_empty() {
                widgets::small_weak(ui, tr("console.empty"));
                return;
            }
            let row_h = ui.text_style_height(&egui::TextStyle::Monospace) + 4.0;
            egui::ScrollArea::both()
                .auto_shrink([false, false])
                .stick_to_bottom(self.console.follow)
                .show_rows(ui, row_h, matches.len(), |ui, range| {
                    for &i in &matches[range] {
                        let Some(line) = self.console.tail.get(i) else {
                            continue;
                        };
                        let color = match line.level {
                            Level::Error => theme::BAD,
                            Level::Warn => theme::WARN,
                            Level::Info => theme::TEXT,
                            Level::Other => theme::TEXT_2,
                        };
                        let text = RichText::new(&line.text).monospace().color(color);
                        let text = match line.level {
                            Level::Error => text.background_color(theme::Tone::Bad.fill()),
                            Level::Warn => text.background_color(theme::Tone::Warn.fill()),
                            _ => text,
                        };
                        ui.add(egui::Label::new(text).extend());
                    }
                });
        });
        if copy {
            let text = self.console.tail.text_of(&matches);
            let scrubbed = logs::scrubber_for(&self.folders, &self.settings.game_dir).scrub(&text);
            ui.ctx().copy_text(scrubbed);
            self.info(trf("console.copied", &[("n", &matches.len().to_string())]));
        }
        if help {
            let text =
                launchlog::help_text(&logs::scrubber_for(&self.folders, &self.settings.game_dir));
            ui.ctx().copy_text(text);
            self.info(tr("console.help.copied"));
        }
        if switch {
            if self.console.launcher {
                self.console.launcher = false;
                self.console.path = None;
                self.console.open(&self.folders, self.session.as_ref());
            } else if let Some(p) = launchlog::path() {
                self.console.follow_file(p);
                self.console.launcher = true;
            }
        }
        if open {
            let dir = self
                .console
                .path
                .as_ref()
                .and_then(|p| p.parent().map(|d| d.to_path_buf()))
                .unwrap_or_else(|| self.folders.logs());
            shell::open_path(&dir);
        }
    }
}
