//! Options > Keyboard and mouse keys: the native program's `bindings.ini`
//! (see `engine::bindings`), each control with its keys, the keys two
//! controls now share, and Save (the file as it was kept in `backups`
//! first). A running game takes a saved file at once.

use std::path::PathBuf;

use eframe::egui::{self, RichText};

use super::App;
use super::theme::{self, Tone};
use super::widgets;
use crate::engine::bindings::{self, Clash};
use crate::i18n::{tr, trf};

/// The editor's state: closed until it is opened.
#[derive(Default)]
pub struct KeysView {
    pub open: bool,
    /// The file the program reads, and whether it is there.
    path: Option<(PathBuf, bool)>,
    /// The file as read, and as edited.
    read: String,
    draft: String,
    keys: Vec<String>,
}

impl App {
    /// Reads the file again (on opening, after saving).
    fn load_keys(&mut self) {
        let program = self.engine_path();
        let (path, there) = bindings::path(&program, &self.folders.data());
        let text = if there {
            match std::fs::read_to_string(&path) {
                Ok(t) => t,
                Err(e) => {
                    self.error(trf("err.generic", &[("err", &e.to_string())]));
                    String::new()
                }
            }
        } else {
            String::new()
        };
        self.keys.read = text.clone();
        self.keys.draft = text;
        self.keys.path = Some((path, there));
        if self.keys.keys.is_empty() {
            self.keys.keys = bindings::all_keys();
        }
    }

    fn save_keys(&mut self, text: String) {
        let Some((path, _)) = self.keys.path.clone() else {
            return;
        };
        let backup = self.folders.backups().join(format!(
            "bindings-{}.ini",
            crate::fsutil::Stamp::now().file_stamp()
        ));
        match bindings::save(&path, &text, &backup) {
            Ok(_) => {
                crate::tools::launchlog::info("keys", &format!("saved {}", path.display()));
                self.info(tr("keys.saved"));
            }
            Err(e) => self.error(trf("err.generic", &[("err", &e.to_string())])),
        }
        self.load_keys();
    }

    pub(super) fn keys_card(&mut self, ui: &mut egui::Ui, q: &str) {
        let mut toggle = false;
        let mut save = None;
        widgets::card(ui, |ui| {
            widgets::head(ui, tr("keys.title"), Some(tr("keys.desc")), |ui| {
                let label = if self.keys.open {
                    tr("btn.close")
                } else {
                    tr("keys.edit")
                };
                if widgets::secondary_icon(ui, theme::icon::KEYBOARD, label, true).clicked() {
                    toggle = true;
                }
            });
            if !self.keys.open {
                return;
            }
            widgets::body(ui, |ui| save = self.keys_body(ui, q));
        });
        if toggle {
            self.keys.open = !self.keys.open;
            if self.keys.open {
                self.load_keys();
            }
        }
        if let Some(text) = save {
            self.save_keys(text);
        }
    }

    /// The list; `Some(text)`: save it.
    fn keys_body(&mut self, ui: &mut egui::Ui, q: &str) -> Option<String> {
        let (path, there) = self.keys.path.clone()?;
        let mut save = None;
        widgets::fact(ui, tr("keys.file"), |ui| {
            ui.add(
                egui::Label::new(
                    RichText::new(self.shown_path(&path))
                        .font(theme::mono(theme::T_SMALL))
                        .color(theme::TEXT_2),
                )
                .truncate(),
            );
        });
        if !there {
            widgets::weak(ui, tr("keys.none"));
            if widgets::secondary(ui, tr("keys.make"), true).clicked() {
                save = Some(bindings::USUAL.to_string());
            }
            return save;
        }
        let changed = self.keys.draft != self.keys.read;
        let clashes = bindings::clashes(&self.keys.draft);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = theme::S2;
            if widgets::primary(ui, tr("keys.save"), egui::Vec2::ZERO, changed).clicked() {
                save = Some(self.keys.draft.clone());
            }
            if widgets::ghost(ui, tr("keys.undo"), changed).clicked() {
                self.keys.draft = self.keys.read.clone();
            }
            if widgets::ghost(ui, tr("keys.usual"), self.keys.draft != bindings::USUAL).clicked() {
                self.keys.draft = bindings::USUAL.to_string();
            }
            if clashes.is_empty() {
                widgets::badge_icon(ui, theme::icon::CHECK, tr("keys.no_clash"), Tone::Good);
            } else {
                widgets::badge_icon(
                    ui,
                    theme::icon::WARNING,
                    &trf("keys.clashes", &[("n", &clashes.len().to_string())]),
                    Tone::Warn,
                );
            }
        });
        widgets::small_weak(ui, tr("keys.live"));
        ui.add_space(theme::S2);
        let keys = self.keys.keys.clone();
        let none = tr("keys.no_key").to_string();
        let mut edit: Option<(&'static bindings::Control, Vec<String>)> = None;
        for (c, now) in bindings::keys_in(&self.keys.draft) {
            let label = tr(&c.label_key()).to_string();
            if !q.is_empty() && !label.to_lowercase().contains(q) {
                continue;
            }
            let mine: Vec<&Clash> = clashes
                .iter()
                .filter(|x| x.a == c.key || x.b == c.key)
                .collect();
            let slots = if c.single { 1 } else { now.len().max(2) };
            let mut next = now.clone();
            widgets::row_with(
                ui,
                &label,
                "",
                |ui| {
                    for x in &mine {
                        let other = if x.a == c.key { x.b } else { x.a };
                        let other = bindings::find(other)
                            .map(|o| tr(&o.label_key()).to_string())
                            .unwrap_or_default();
                        widgets::badge_icon(
                            ui,
                            theme::icon::WARNING,
                            &trf("keys.clash", &[("k", &x.key), ("c", &other)]),
                            Tone::Warn,
                        );
                    }
                    if now
                        .iter()
                        .any(|k| bindings::PROGRAM_KEYS.contains(&k.as_str()))
                    {
                        widgets::badge(ui, tr("keys.program_key"), Tone::Neutral)
                            .on_hover_text(tr("keys.program_key.tip"));
                    }
                },
                |ui| {
                    // Right to left: the last slot first.
                    for i in (0..slots).rev() {
                        let current = now.get(i).cloned().unwrap_or_default();
                        if let Some(k) = widgets::key_select(ui, (c.key, i), &current, &keys, &none)
                        {
                            if i < next.len() {
                                next[i] = k;
                            } else {
                                next.push(k);
                            }
                        }
                    }
                },
            );
            next.retain(|k| !k.is_empty());
            let mut seen = Vec::new();
            next.retain(|k| {
                let new = !seen.contains(k);
                seen.push(k.clone());
                new
            });
            if next != now {
                edit = Some((c, next));
            }
        }
        if let Some((c, k)) = edit {
            self.keys.draft = bindings::with_value(&self.keys.draft, c, &bindings::value_of(&k));
        }
        save
    }
}

/// Whether the search keeps the card (its title, line or a control's name).
pub(super) fn listed(q: &str) -> bool {
    q.is_empty()
        || tr("keys.title").to_lowercase().contains(q)
        || tr("keys.desc").to_lowercase().contains(q)
        || bindings::CONTROLS
            .iter()
            .any(|c| tr(&c.label_key()).to_lowercase().contains(q))
}
