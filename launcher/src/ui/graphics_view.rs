//! The Graphics & display page: the engine's picture settings, read from
//! and written to its own `settings.ini` (the F10 menu shows the same).
//! Every change backs the file up first and is written atomically.

use eframe::egui::{self, RichText};

use super::App;
use super::play::value_label;
use super::theme::{self, Tone};
use super::widgets;
use crate::config::Console;
use crate::config::graphics::{self, Group};
use crate::config::vram::{self, Trim, Verdict};
use crate::i18n::{tr, trf};

impl App {
    pub(super) fn graphics_page(&mut self, ui: &mut egui::Ui) {
        widgets::page_title(ui, tr("nav.graphics"), tr("gfx.title"), tr("gfx.sub"));
        let locked = self.running();
        let changes = graphics::picture_changes(&self.ini);
        let file = self.shown_path(&self.settings_ini());
        let mut reset = false;
        let mut undo = false;
        let can_undo = self.undo.is_some() && !locked;
        widgets::card(ui, |ui| {
            // One content block: the state and the file on the left, Reset
            // centred against them on the right.
            widgets::split_row(
                ui,
                "gfx-state",
                0.0,
                160.0,
                |ui| {
                    ui.spacing_mut().item_spacing.y = theme::S2;
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = theme::S3;
                        if changes.is_empty() {
                            widgets::badge_icon(
                                ui,
                                theme::icon::VERIFIED,
                                tr("glance.native"),
                                Tone::Good,
                            );
                            widgets::weak(ui, tr("gfx.is_native"));
                        } else {
                            widgets::badge_icon(
                                ui,
                                theme::icon::WARNING,
                                &trf("glance.changes", &[("n", &changes.len().to_string())]),
                                Tone::Warn,
                            );
                            widgets::weak(ui, tr("gfx.not_native"));
                        }
                    });
                    if locked {
                        widgets::icon_note(ui, theme::icon::LOCK, tr("gfx.locked"));
                    }
                    widgets::icon_note(
                        ui,
                        theme::icon::DESCRIPTION,
                        &trf("gfx.file", &[("f", &file)]),
                    );
                },
                |ui| {
                    ui.vertical(|ui| {
                        if widgets::secondary_icon(
                            ui,
                            theme::icon::RESTORE,
                            tr("gfx.reset"),
                            !locked && !changes.is_empty(),
                        )
                        .clicked()
                        {
                            reset = true;
                        }
                        if can_undo
                            && widgets::ghost_icon(ui, theme::icon::UNDO, tr("preset.undo"), true)
                                .clicked()
                        {
                            undo = true;
                        }
                    });
                },
            );
        });
        if reset {
            let all: Vec<(&str, &str, &str)> = graphics::all()
                .filter(|s| s.picture)
                .map(|s| (s.section, s.key, s.fair))
                .collect();
            self.write_undoable(&all, None, tr("gfx.reset_done"));
        }
        if undo {
            self.undo_last();
        }
        ui.add_space(theme::S4);
        self.vram_card(ui, locked);
        ui.add_space(theme::S4);
        widgets::search_field(ui, &mut self.gfx_search, tr("search.hint"), 320.0);
        let q = self.gfx_search.trim().to_lowercase();
        let mut shown = 0;
        // (The native program's own rows around the title are on the Options page.)
        for group in Group::ALL.into_iter().filter(|g| g.on_graphics_page()) {
            if !q.is_empty() && !graphics::all().any(|s| s.group == group && hit(&q, s)) {
                continue;
            }
            shown += 1;
            ui.add_space(theme::S4);
            self.graphics_group(ui, group, locked, &q);
        }
        if shown == 0 {
            ui.add_space(theme::S3);
            widgets::weak(ui, tr("search.none"));
        }
    }

    /// The VRAM estimate for the settings now: a bar of its parts against
    /// the budget, the verdict, and the trims that would give room (each one
    /// click, undone with Undo). Advice only.
    fn vram_card(&mut self, ui: &mut egui::Ui, locked: bool) {
        let hw = self.hw();
        let mut picture = vram::Picture::read(self.settings.console, &self.ini);
        // The program's cap on the card's memory: the profile's while it is
        // on, else its menu file's row.
        picture.card_budget_mb = self
            .settings
            .profile_on
            .then(|| self.settings.profile.get("HUSTLER_CARD_BUDGET_MB").cloned())
            .flatten()
            .or_else(|| {
                crate::engine::ini::IniDoc::load(&self.menu_ini())
                    .ok()
                    .and_then(|d| d.get("card_budget").map(str::to_string))
            })
            .and_then(|w| vram::card_budget_of(&w));
        let cap_hint = vram::small_card_cap(&hw, picture.card_budget_mb);
        let fit = vram::fit(&hw, &picture);
        let mut picked: Option<Trim> = None;
        widgets::card(ui, |ui| {
            widgets::head(ui, tr("vram.title"), Some(tr("vram.desc")), |ui| {
                if fit.budget_mb > 0 {
                    let (c, tone) = match fit.verdict {
                        Verdict::Fits => (theme::icon::CHECK_CIRCLE, Tone::Good),
                        Verdict::Tight => (theme::icon::WARNING, Tone::Warn),
                        Verdict::Over => (theme::icon::ERROR, Tone::Bad),
                    };
                    widgets::badge_icon(ui, c, tr(fit.verdict.key()), tone);
                }
            });
            widgets::body(ui, |ui| {
                if fit.budget_mb <= 0 {
                    widgets::weak(ui, tr("vram.unknown"));
                    return;
                }
                vram_bar(ui, &fit);
                let gb = |mb: i64| format!("{:.1}", mb as f64 / 1024.0);
                widgets::small_weak(
                    ui,
                    &trf(
                        "vram.line",
                        &[
                            ("e", &gb(fit.estimate_mb)),
                            ("b", &gb(fit.budget_mb)),
                            ("t", &gb(fit.total_mb)),
                        ],
                    ),
                );
                let parts: Vec<String> = fit
                    .segments
                    .iter()
                    .map(|s| format!("{} {}", tr(s.id), gb(s.mb)))
                    .collect();
                widgets::small_weak(ui, &parts.join(" · "));
                if let Some(cap) = picture.card_budget_mb {
                    widgets::small_weak(ui, &trf("vram.capped", &[("b", &gb(cap))]));
                }
                if let Some(cap) = cap_hint {
                    widgets::icon_note(
                        ui,
                        theme::icon::INFO,
                        &trf("vram.small_card", &[("b", &cap.to_string())]),
                    );
                }
                if !fit.trims.is_empty() {
                    ui.add_space(theme::S2);
                    widgets::eyebrow(ui, tr("vram.trims"));
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = egui::Vec2::new(theme::S2, theme::S2);
                        for &t in fit.trims.iter().take(3) {
                            if widgets::secondary(ui, tr(trim_key(t)), !locked).clicked() {
                                picked = Some(t);
                            }
                        }
                    });
                }
            });
        });
        if let Some(t) = picked {
            if t.key == "console" {
                self.write_undoable(&[], Some(Console::SeriesS), tr(trim_key(t)));
            } else {
                let section = graphics::find(t.key)
                    .map(|s| s.section)
                    .unwrap_or("picture");
                self.write_undoable(&[(section, t.key, t.value)], None, tr(trim_key(t)));
            }
        }
    }

    pub(super) fn graphics_group(
        &mut self,
        ui: &mut egui::Ui,
        group: Group,
        locked: bool,
        q: &str,
    ) {
        let mut writes: Vec<(&'static str, &'static str, String)> = Vec::new();
        let program = self.engine_path();
        let engine_dir = program
            .parent()
            .map(|p| p.to_path_buf())
            .unwrap_or_default();
        let hw = self.hw();
        // The title's quality keys are folded away unless opened or searched.
        let foldable = group == Group::GameQuality && q.is_empty();
        let mut open = self.open_quality;
        widgets::card(ui, |ui| {
            widgets::head(
                ui,
                tr(group.key()),
                Some(tr(&format!("{}.desc", group.key()))),
                |ui| {
                    if foldable {
                        let (label, chevron) = if open {
                            (tr("gfx.hide"), theme::icon::EXPAND_MORE)
                        } else {
                            (tr("gfx.show"), theme::icon::CHEVRON_RIGHT)
                        };
                        if widgets::ghost_icon(ui, chevron, label, true).clicked() {
                            open = !open;
                        }
                    }
                },
            );
            if foldable && !open {
                return;
            }
            widgets::body(ui, |ui| {
                let mut first = true;
                for s in graphics::all().filter(|s| s.group == group && (q.is_empty() || hit(q, s)))
                {
                    if !first {
                        widgets::divider(ui);
                    }
                    first = false;
                    let current = s.current(&self.ini);
                    let changed = s.picture && s.changed_from_fair(&current);
                    let offered = graphics::offered(s, &self.ini);
                    let mut values: Vec<&str> = offered.iter().map(String::as_str).collect();
                    if !values.contains(&current.as_str()) {
                        values.insert(0, current.as_str());
                    }
                    widgets::row_with(
                        ui,
                        tr(&s.title_key()),
                        tr(&s.desc_key()),
                        |ui| {
                            if changed {
                                widgets::badge_icon(
                                    ui,
                                    theme::icon::WARNING,
                                    tr("gfx.changes_picture"),
                                    Tone::Warn,
                                )
                                .on_hover_text(trf(
                                    "gfx.fair_is",
                                    &[("v", &value_label(s.key, s.fair))],
                                ));
                            }
                        },
                        |ui| {
                            ui.add_enabled_ui(!locked, |ui| {
                                if let Some(v) =
                                    widgets::select(ui, s.key, &current, &values, |v| {
                                        value_label(s.key, v)
                                    })
                                {
                                    writes.push((s.section, s.key, v));
                                }
                            });
                        },
                    );
                    if s.key == "upscaler"
                        && current == "fsr"
                        && !(engine_dir.join("amd_fidelityfx_loader_dx12.dll").is_file()
                            || crate::engine::native::fsr_dir(&program).is_some())
                    {
                        warn_line(ui, tr("warn.fsr_dlls"));
                    }
                    if let Some(k) = xess_missing(s.key, &current, &self.ini, &engine_dir) {
                        warn_line(ui, tr(k));
                    }
                    if s.key == "upscaler"
                        && current == "dlss"
                        && self
                            .hw
                            .as_ref()
                            .is_some_and(|h| h.gpu_vendor != crate::system::GpuVendor::Nvidia)
                    {
                        warn_line(ui, tr("warn.dlss_not_nvidia"));
                    }
                    if s.key == "frame_generation"
                        && !matches!(current.as_str(), "off" | "default")
                        && matches!(self.ini.value("upscaler").as_str(), "off" | "default")
                    {
                        warn_line(ui, tr("warn.fg_needs_upscaler"));
                    }
                    if s.key == "frame_generation"
                        && let Some(k) =
                            xess_limit(&current, &self.ini.value("frame_generator"), &hw)
                    {
                        warn_line(ui, tr(k));
                    }
                }
            });
        });
        self.open_quality = open;
        if !writes.is_empty() {
            let w: Vec<(&str, &str, &str)> = writes
                .iter()
                .map(|(a, b, c)| (*a, *b, c.as_str()))
                .collect();
            self.write_ini(&w);
        }
    }
}

/// The warning for a frame generation multiplier XeSS will not make: 2x at
/// most on AMD and NVIDIA cards, 4x at most anywhere.
fn xess_limit(
    multiplier: &str,
    generator: &str,
    hw: &crate::system::Hardware,
) -> Option<&'static str> {
    use crate::system::GpuVendor;
    if generator != "xess" {
        return None;
    }
    let n: u32 = multiplier.strip_suffix('x')?.parse().ok()?;
    let most = match hw.gpu_vendor {
        GpuVendor::Intel => 4,
        GpuVendor::Amd | GpuVendor::Nvidia => 2,
        GpuVendor::Other => return None,
    };
    (n > most).then_some(if most == 2 {
        "warn.xess_2x"
    } else {
        "warn.xess_4x"
    })
}

/// The native program's XeSS files a choice needs and the build lacks:
/// `xess\libxess.dll` for XeSS upscaling, `xess\libxess_fg.dll` and
/// `xess\libxell.dll` for XeSS frame generation.
fn xess_missing(
    key: &str,
    current: &str,
    doc: &crate::engine::ini::IniDoc,
    bin: &std::path::Path,
) -> Option<&'static str> {
    let xess = bin.join("xess");
    match key {
        "upscaler" if current == "xess" && !xess.join("libxess.dll").is_file() => {
            Some("warn.xess_dlls")
        }
        "frame_generator"
            if current == "xess"
                && !matches!(doc.value("frame_generation").as_str(), "off" | "default")
                && !(xess.join("libxess_fg.dll").is_file()
                    && xess.join("libxell.dll").is_file()) =>
        {
            Some("warn.xess_fg_dlls")
        }
        _ => None,
    }
}

/// The search matches a setting's title or line (`q` lower-case).
pub(super) fn hit(q: &str, s: &graphics::Setting) -> bool {
    tr(&s.title_key()).to_lowercase().contains(q) || tr(&s.desc_key()).to_lowercase().contains(q)
}

fn trim_key(t: Trim) -> &'static str {
    match (t.key, t.value) {
        ("frame_warp", _) => "vram.trim.frame_warp",
        ("texture_detail", "1 level down") => "vram.trim.texture_1",
        ("texture_detail", _) => "vram.trim.texture_2",
        ("frame_generation", _) => "vram.trim.frame_generation",
        ("upscaler_mode", _) => "vram.trim.upscaler_mode",
        _ => "vram.trim.console",
    }
}

/// The estimate's parts side by side against the budget (the line).
fn vram_bar(ui: &mut egui::Ui, fit: &vram::Fit) {
    let width = ui.available_width().min(560.0);
    let (rect, _) = ui.allocate_exact_size(egui::Vec2::new(width, 10.0), egui::Sense::hover());
    let p = ui.painter();
    let full = (fit.budget_mb.max(fit.estimate_mb) as f32 * 1.05).max(1.0);
    p.rect_filled(rect, 5.0, theme::INSET);
    let colors = [
        theme::ACCENT,
        theme::TEXT_2,
        theme::TEXT_3,
        theme::LINE_STRONG,
    ];
    let mut x = rect.left();
    for (i, s) in fit.segments.iter().enumerate() {
        let w = rect.width() * s.mb as f32 / full;
        let r =
            egui::Rect::from_min_size(egui::pos2(x, rect.top()), egui::Vec2::new(w, rect.height()));
        p.rect_filled(r, 0.0, colors[i.min(colors.len() - 1)]);
        x += w;
    }
    let bx = rect.left() + rect.width() * fit.budget_mb as f32 / full;
    let line = match fit.verdict {
        Verdict::Fits => theme::GOOD,
        Verdict::Tight => theme::WARN,
        Verdict::Over => theme::BAD,
    };
    p.line_segment(
        [
            egui::pos2(bx, rect.top() - 3.0),
            egui::pos2(bx, rect.bottom() + 3.0),
        ],
        egui::Stroke::new(2.0, line),
    );
}

/// A warning under a setting: the icon and the reason, in the status colour.
fn warn_line(ui: &mut egui::Ui, text: &str) {
    widgets::icon_text(
        ui,
        theme::icon::WARNING,
        theme::WARN,
        RichText::new(text)
            .font(theme::regular(theme::T_SMALL))
            .color(theme::WARN),
        theme::T_SMALL,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::system::{GpuVendor, Hardware};

    #[test]
    fn xess_multiplier_warnings() {
        let amd = Hardware {
            gpu_vendor: GpuVendor::Amd,
            ..Default::default()
        };
        assert_eq!(xess_limit("2x", "xess", &amd), None);
        assert_eq!(xess_limit("3x", "xess", &amd), Some("warn.xess_2x"));
        assert_eq!(xess_limit("4x", "xess", &amd), Some("warn.xess_2x"));
        assert_eq!(xess_limit("4x", "fsr", &amd), None);
        assert_eq!(xess_limit("off", "xess", &amd), None);
        let intel = Hardware {
            gpu_vendor: GpuVendor::Intel,
            ..Default::default()
        };
        assert_eq!(xess_limit("4x", "xess", &intel), None);
        assert_eq!(xess_limit("5x", "xess", &intel), Some("warn.xess_4x"));
    }
}
