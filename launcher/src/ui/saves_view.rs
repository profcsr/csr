//! The Saves page: export, import (with undo), backups.

use std::path::Path;

use eframe::egui::{self, RichText};

use super::theme::Tone;
use super::{App, Dialog, shell, theme, widgets};
use crate::fsutil::{Stamp, human_size};
use crate::i18n::{tr, trf};
use crate::saves::{self, SaveError};

impl App {
    pub(super) fn saves_page(&mut self, ui: &mut egui::Ui) {
        let saves_dir = self.saves_dir();
        let backups_dir = self.folders.backups();
        let busy = self.running();
        let count = saves::container_count(&saves_dir);
        let players = saves::players(&self.folders.title_data(&self.settings.game_folder()));
        let mut player_pick: Option<String> = None;
        let mut cancel_staged = false;
        widgets::page_title(ui, tr("nav.saves"), tr("saves.title"), tr("saves.sub"));

        widgets::card(ui, |ui| {
            widgets::head(ui, tr("saves.location"), None, |ui| {
                if widgets::secondary_icon(
                    ui,
                    theme::icon::FOLDER_OPEN,
                    tr("btn.open_folder"),
                    true,
                )
                .clicked()
                {
                    let target = if saves_dir.is_dir() {
                        saves_dir.clone()
                    } else {
                        self.folders.root().to_path_buf()
                    };
                    shell::open_path(&target);
                }
            });
            widgets::body(ui, |ui| {
                let backups = saves::all_backups(&backups_dir).len();
                widgets::stat_tiles(
                    ui,
                    vec![
                        widgets::Stat::new(tr("saves.containers"), count.to_string(), ""),
                        widgets::Stat::new(tr("saves.backups"), backups.to_string(), ""),
                    ],
                    2,
                );
                ui.add_space(theme::S1);
                // The native program's player profiles: each has saves of its own.
                if players.len() > 1 {
                    let current = self.settings.player_id().to_string();
                    let ids: Vec<&str> = players.iter().map(|p| p.id.as_str()).collect();
                    widgets::row(ui, tr("saves.player"), tr("saves.player.desc"), |ui| {
                        ui.add_enabled_ui(!busy, |ui| {
                            player_pick = widgets::select(ui, "player", &current, &ids, |id| {
                                players
                                    .iter()
                                    .find(|p| p.id == id)
                                    .map(|p| p.name.clone())
                                    .unwrap_or_else(|| id.to_string())
                            });
                        });
                    });
                }
                widgets::icon_note(ui, theme::icon::LOCK, tr("saves.never_changed"));
                // An import that waits for the native program's next start.
                if saves::staged(&self.player_data()) {
                    ui.add_space(theme::S1);
                    widgets::notice(ui, Tone::Accent, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            widgets::weak(ui, tr("saves.waiting"));
                            if widgets::ghost(ui, tr("saves.waiting.cancel"), !busy).clicked() {
                                cancel_staged = true;
                            }
                        });
                    });
                }
                if busy {
                    widgets::icon_text(
                        ui,
                        theme::icon::ERROR,
                        theme::BAD,
                        RichText::new(tr("saves.busy"))
                            .font(theme::regular(theme::T_SMALL))
                            .color(theme::BAD),
                        theme::T_SMALL,
                    );
                }
            });
        });
        ui.add_space(theme::S4);

        widgets::card(ui, |ui| {
            widgets::head(ui, tr("saves.move"), None, |_| {});
            widgets::body(ui, |ui| {
                widgets::row(
                    ui,
                    tr("saves.export.title"),
                    tr("saves.export.desc"),
                    |ui| {
                        if widgets::secondary_icon(
                            ui,
                            theme::icon::UPLOAD,
                            tr("saves.export"),
                            count > 0,
                        )
                        .clicked()
                        {
                            self.export_saves();
                        }
                    },
                );
                widgets::divider(ui);
                widgets::row(ui, tr("saves.share.title"), tr("saves.share.desc"), |ui| {
                    if widgets::secondary_icon(
                        ui,
                        theme::icon::UPLOAD,
                        tr("saves.share"),
                        count > 0,
                    )
                    .clicked()
                    {
                        self.share_saves();
                    }
                });
                widgets::divider(ui);
                widgets::row(ui, tr("saves.import"), tr("saves.import.desc"), |ui| {
                    if widgets::secondary_icon(
                        ui,
                        theme::icon::FOLDER,
                        tr("saves.import_folder"),
                        !busy,
                    )
                    .clicked()
                        && let Some(dir) = rfd::FileDialog::new().pick_folder()
                    {
                        self.ask_replace(dir, false);
                    }
                    if widgets::secondary_icon(
                        ui,
                        theme::icon::ARCHIVE,
                        tr("saves.import_zip"),
                        !busy,
                    )
                    .clicked()
                        && let Some(zip) = rfd::FileDialog::new()
                            .add_filter("zip", &["zip"])
                            .pick_file()
                    {
                        self.ask_replace(zip, false);
                    }
                });
                if let Some(undo) = self.undo_backup() {
                    widgets::divider(ui);
                    widgets::row(ui, tr("saves.undo"), tr("saves.undo.desc"), |ui| {
                        if widgets::secondary_icon(ui, theme::icon::UNDO, tr("saves.undo"), !busy)
                            .clicked()
                        {
                            self.undo(&undo);
                        }
                    });
                }
            });
        });
        ui.add_space(theme::S4);

        widgets::card(ui, |ui| {
            widgets::head(
                ui,
                tr("saves.backups"),
                Some(tr("saves.backups.desc")),
                |ui| {
                    if widgets::secondary_icon(
                        ui,
                        theme::icon::FOLDER_OPEN,
                        tr("btn.open_folder"),
                        backups_dir.is_dir(),
                    )
                    .clicked()
                    {
                        shell::open_path(&backups_dir);
                    }
                },
            );
            widgets::body(ui, |ui| {
                let backups = saves::all_backups(&backups_dir);
                if backups.is_empty() {
                    widgets::weak(ui, tr("saves.backups.none"));
                }
                for (i, b) in backups.iter().enumerate() {
                    if i > 0 {
                        widgets::divider(ui);
                    }
                    let name = b
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    let size = std::fs::metadata(b)
                        .map(|m| human_size(m.len()))
                        .unwrap_or_default();
                    widgets::list_row(
                        ui,
                        Some((theme::icon::ARCHIVE, theme::TEXT_2)),
                        &name,
                        &size,
                        |ui| {
                            if widgets::secondary_icon(
                                ui,
                                theme::icon::RESTORE,
                                tr("saves.restore"),
                                !busy,
                            )
                            .clicked()
                            {
                                self.ask_replace(b.clone(), true);
                            }
                        },
                    );
                }
            });
        });
        if let Some(p) = player_pick {
            self.settings.player = p;
        }
        if cancel_staged {
            match saves::cancel_staged(&self.player_data()) {
                Ok(()) => self.info(tr("saves.waiting.cancelled")),
                Err(e) => self.save_error(&SaveError::Io(e)),
            }
        }
    }

    /// The backup taken before the last import, if it is still there.
    fn undo_backup(&self) -> Option<std::path::PathBuf> {
        let name = self.settings.undo_import.trim();
        if name.is_empty() || name.contains(['\\', '/']) {
            return None;
        }
        let path = self.folders.backups().join(name);
        path.is_file().then_some(path)
    }

    fn export_saves(&mut self) {
        let default = format!("csr-saves-{}.zip", Stamp::now().date());
        let Some(dest) = rfd::FileDialog::new()
            .add_filter("zip", &["zip"])
            .set_file_name(default)
            .save_file()
        else {
            return;
        };
        match saves::export(&self.saves_dir(), &dest) {
            Ok(n) => {
                self.info(trf("saves.exported", &[("n", &n.to_string())]));
                if let Some(b) = self.banner.as_mut() {
                    b.reveal = Some(dest);
                }
            }
            Err(e) => self.save_error(&e),
        }
    }

    /// The save in the native program's sharing format (its menu imports it).
    fn share_saves(&mut self) {
        let default = format!("csr-save-{}.zip", Stamp::now().date());
        let Some(dest) = rfd::FileDialog::new()
            .add_filter("zip", &["zip"])
            .set_file_name(default)
            .save_file()
        else {
            return;
        };
        match saves::export_share(&self.player_data(), &dest) {
            Ok(n) => {
                self.info(trf("saves.exported", &[("n", &n.to_string())]));
                if let Some(b) = self.banner.as_mut() {
                    b.reveal = Some(dest);
                }
            }
            Err(e) => self.save_error(&e),
        }
    }

    /// Asks before replacing saves that exist; imports at once otherwise.
    fn ask_replace(&mut self, source: std::path::PathBuf, restore: bool) {
        if saves::has_saves(&self.saves_dir()) {
            self.dialog = Some(Dialog::ReplaceSaves { source, restore });
        } else {
            self.replace_saves(&source, restore);
        }
    }

    pub(super) fn replace_saves(&mut self, source: &Path, restore: bool) {
        if self.running() {
            return self.error(tr("saves.busy"));
        }
        match self.import_from(source) {
            Ok(done) => {
                self.settings.undo_import = done
                    .backup
                    .as_ref()
                    .and_then(|b| b.file_name())
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                if done.staged {
                    self.info(trf("saves.staged", &[("n", &done.files.to_string())]));
                } else if restore {
                    self.info(tr("saves.restored"));
                } else {
                    self.info(trf("saves.imported", &[("n", &done.files.to_string())]));
                }
            }
            Err(e) => self.save_error(&e),
        }
    }

    /// The chosen player profile's folder.
    fn player_data(&self) -> std::path::PathBuf {
        self.folders
            .player_data(&self.settings.game_folder(), self.settings.player_id())
    }

    /// An import: the saves and storage staged for the program's next start.
    fn import_from(&self, source: &Path) -> Result<saves::Imported, SaveError> {
        saves::import_native(source, &self.player_data(), &self.folders.backups())
    }

    fn undo(&mut self, backup: &Path) {
        let undone = self.import_from(backup);
        match undone {
            Ok(done) => {
                self.settings.undo_import.clear();
                self.info(tr(if done.staged {
                    "saves.undone_staged"
                } else {
                    "saves.undone"
                }));
            }
            Err(e) => self.save_error(&e),
        }
    }

    fn save_error(&mut self, e: &SaveError) {
        let text = match e.detail() {
            Some(d) => trf(e.message_key(), &[("err", &d)]),
            None => tr(e.message_key()).to_string(),
        };
        self.error(text);
    }
}
