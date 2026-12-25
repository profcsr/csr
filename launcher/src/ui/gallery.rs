//! The widget gallery, for developers only (`--page gallery`): every
//! building block of the look on one page with sample values, so a change
//! to the theme can be reviewed at a glance. Not in the navigation; the
//! sample texts are not translated on purpose.

use eframe::egui::{self, Vec2};

use super::theme::{self, Tone, icon};
use super::widgets::{self, Cell, Kind, Prov, Stat};

/// The gallery's own sample state.
pub struct Gallery {
    switch_on: bool,
    switch_off: bool,
    segment: usize,
    chip: usize,
    slider: f32,
    search: String,
    pick: String,
}

impl Default for Gallery {
    fn default() -> Self {
        Self {
            switch_on: true,
            switch_off: false,
            segment: 0,
            chip: 1,
            slider: 60.0,
            search: String::new(),
            pick: "Balanced".into(),
        }
    }
}

impl Gallery {
    pub fn ui(&mut self, ui: &mut egui::Ui) {
        widgets::page_title(
            ui,
            "Developer",
            "Widget gallery",
            "Every building block of csr's look, with sample values.",
        );
        widgets::card(ui, |ui| {
            widgets::head(
                ui,
                "Type and alignment",
                Some(
                    "The same sentence in the rail's style and the text styles; icons beside text.",
                ),
                |ui| {
                    widgets::secondary_icon(ui, icon::REFRESH, "Action", true);
                },
            );
            widgets::body(ui, |ui| {
                let line = "Graphics & display, 1080p: the picture, as it is.";
                for (label, font, color) in [
                    ("rail 15/500", theme::medium(theme::T_BODY), theme::TEXT),
                    ("body 15/400", theme::regular(theme::T_BODY), theme::TEXT),
                    ("desc 15/400", theme::regular(theme::T_BODY), theme::TEXT_2),
                    (
                        "small 13/400",
                        theme::regular(theme::T_SMALL),
                        theme::TEXT_3,
                    ),
                ] {
                    ui.horizontal(|ui| {
                        let g = ui
                            .painter()
                            .layout_no_wrap(line.to_string(), font.clone(), color);
                        let w = g.size().x;
                        ui.label(egui::RichText::new(line).font(font).color(color));
                        ui.label(
                            egui::RichText::new(format!("{label} · {w:.1} pt"))
                                .font(theme::regular(theme::T_SMALL))
                                .color(theme::TEXT_3),
                        );
                    });
                }
                widgets::divider(ui);
                ui.horizontal(|ui| {
                    widgets::icon(ui, icon::CHECK_CIRCLE, theme::ICON, theme::GOOD);
                    ui.label("Icon and text on one line");
                    widgets::badge_icon(ui, icon::VERIFIED, "Native", Tone::Good);
                    widgets::badge_icon(ui, icon::WARNING, "2 changed", Tone::Warn);
                    widgets::secondary_icon(ui, icon::RESTORE, "Reset", true);
                });
                widgets::check_line(
                    ui,
                    Some(true),
                    theme::GOOD,
                    "A check line whose text is long enough to wrap onto a second line, so the icon must stay on the first line's middle of the text beside it.",
                );
                widgets::icon_note(ui, icon::DESCRIPTION, "File: data\\1A2B3C4D\\settings.ini");
            });
        });
        ui.add_space(theme::S4);
        widgets::card(ui, |ui| {
            widgets::head(
                ui,
                "Buttons",
                Some(
                    "Primary, secondary, ghost, danger; 40 and 48 px; disabled; the keyboard focus ring.",
                ),
                |_| {},
            );
            widgets::body(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    widgets::primary_icon(
                        ui,
                        icon::PLAY,
                        "Play",
                        Vec2::new(0.0, theme::H_LARGE),
                        true,
                    );
                    widgets::secondary_icon(ui, icon::FOLDER_OPEN, "Open folder", true);
                    widgets::ghost_icon(ui, icon::COPY, "Copy", true);
                    widgets::danger_icon(ui, icon::DELETE, "Delete", Vec2::ZERO, true);
                    widgets::button(ui, Kind::Primary, None, "Disabled", Vec2::ZERO, false);
                    widgets::icon_button(ui, icon::REFRESH, "Again");
                });
                ui.horizontal_wrapped(|ui| {
                    let r = widgets::secondary(ui, "Focused with the keyboard", true);
                    // Show the ring: give this button focus as Tab would.
                    ui.memory_mut(|m| m.request_focus(r.id));
                    ui.ctx()
                        .data_mut(|d| d.insert_temp(egui::Id::unique("csr.keyboard"), true));
                    widgets::ghost(ui, "Ghost", true);
                });
            });
        });
        ui.add_space(theme::S4);
        widgets::card(ui, |ui| {
            widgets::head(
                ui,
                "Choices",
                Some("Chips, segmented control, switch, select, slider, search."),
                |_| {},
            );
            widgets::body(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    for (i, t) in ["Native (default)", "Recommended", "Performance"]
                        .iter()
                        .enumerate()
                    {
                        if widgets::chip(ui, t, self.chip == i, true).clicked() {
                            self.chip = i;
                        }
                    }
                    widgets::chip(ui, "Custom", false, false);
                });
                ui.allocate_ui(Vec2::new(360.0, theme::H_CONTROL), |ui| {
                    if let Some(i) = widgets::segmented(
                        ui,
                        &["All", "Warnings", "Errors"],
                        Some(self.segment),
                        0.0,
                    ) {
                        self.segment = i;
                    }
                });
                widgets::row(
                    ui,
                    "A switch, on",
                    "Flips on click, Space or Enter.",
                    |ui| widgets::switch(ui, &mut self.switch_on, "on"),
                );
                widgets::divider(ui);
                widgets::row(ui, "A switch, off", "", |ui| {
                    widgets::switch(ui, &mut self.switch_off, "off")
                });
                widgets::divider(ui);
                widgets::row(ui, "A select", "A drop-down of values.", |ui| {
                    if let Some(v) = widgets::select(
                        ui,
                        "gallery-select",
                        &self.pick,
                        &["Quality", "Balanced", "Performance"],
                        |v| v.to_string(),
                    ) {
                        self.pick = v;
                    }
                });
                widgets::divider(ui);
                widgets::row(ui, "A slider", "Drag, click or arrow keys.", |ui| {
                    widgets::slider(ui, &mut self.slider, 0.0..=100.0, 5.0, 200.0, "slider");
                });
                widgets::divider(ui);
                ui.add_space(theme::S2);
                widgets::search_field(ui, &mut self.search, "Filter…", 260.0);
            });
        });
        ui.add_space(theme::S4);
        widgets::card(ui, |ui| {
            widgets::head(
                ui,
                "Status",
                Some("Badges, provenance, notices, progress, help."),
                |_| {},
            );
            widgets::body(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    widgets::badge(ui, "Neutral", Tone::Neutral);
                    widgets::badge(ui, "Accent", Tone::Accent);
                    widgets::badge_icon(ui, icon::CHECK, "Good", Tone::Good);
                    widgets::badge_icon(ui, icon::WARNING, "Warning", Tone::Warn);
                    widgets::badge_icon(ui, icon::ERROR, "Danger", Tone::Bad);
                    widgets::provenance(ui, Prov::Measured);
                    widgets::provenance(ui, Prov::Estimated);
                    widgets::provenance(ui, Prov::NotMeasured);
                    widgets::help(ui, "A short explanation on hover.");
                });
                for tone in [Tone::Good, Tone::Warn, Tone::Bad, Tone::Accent] {
                    widgets::notice(ui, tone, |ui| {
                        ui.label(format!("A {tone:?} notice: what happened and what to do."));
                    });
                }
                ui.add_space(theme::S2);
                widgets::progress(ui, Some(0.62));
            });
        });
        ui.add_space(theme::S4);
        widgets::card(ui, |ui| {
            widgets::head(
                ui,
                "Data",
                Some("Stat tiles, list rows, a table, the terminal, keycaps."),
                |_| {},
            );
            widgets::body(ui, |ui| {
                widgets::stat_tiles(
                    ui,
                    vec![
                        Stat::new("Average", "60.2", "fps")
                            .prov(Prov::Measured)
                            .delta("+1.3", Some(true)),
                        Stat::new("1% low", "50.3", "fps")
                            .prov(Prov::Measured)
                            .delta("-0.4", Some(false)),
                        Stat::new("99th percentile", "19.9", "ms").prov(Prov::Estimated),
                    ],
                    3,
                );
                ui.add_space(theme::S2);
                widgets::list_row(
                    ui,
                    Some((icon::ARCHIVE, theme::TEXT_2)),
                    "saves-auto-2026-12-22_20-11-48.zip",
                    "4.2 KB",
                    |ui| {
                        widgets::secondary_icon(ui, icon::RESTORE, "Restore", true);
                    },
                );
                widgets::divider(ui);
                widgets::list_row(
                    ui,
                    Some((icon::CHECK, theme::GOOD)),
                    "cpu\\avx2\\csr_native.dll",
                    "AVX2 (x86-64-v3)",
                    |ui| {
                        widgets::badge(ui, "Chosen", Tone::Accent);
                    },
                );
                ui.add_space(theme::S2);
                widgets::table(
                    ui,
                    &["Metric", "Now", "Before", "Change"],
                    96.0,
                    vec![
                        vec![
                            Cell::text("Average (fps)"),
                            Cell::num("60.2"),
                            Cell::num("58.9").color(theme::TEXT_2),
                            Cell::num("+1.3").color(theme::GOOD),
                        ],
                        vec![
                            Cell::text("1% low (fps)"),
                            Cell::num("50.3"),
                            Cell::num("50.7").color(theme::TEXT_2),
                            Cell::num("-0.4").color(theme::BAD),
                        ],
                    ],
                );
                ui.add_space(theme::S2);
                widgets::terminal(ui, |ui| {
                    ui.set_width(ui.available_width());
                    for (t, c) in [
                        (
                            "21:04:05  INFO larp_gpu::host: 59.4 fps, 16.8 ms/frame",
                            theme::TEXT_2,
                        ),
                        (
                            "21:04:10  WARN larp_gpu::stream: streaming budget reached",
                            theme::WARN,
                        ),
                        ("21:04:15 ERROR larp_hle::net: request dropped", theme::BAD),
                    ] {
                        ui.label(egui::RichText::new(t).monospace().color(c));
                    }
                });
                ui.add_space(theme::S2);
                ui.horizontal(|ui| {
                    widgets::keycap(ui, "F10");
                    widgets::keycap(ui, "Ctrl");
                    widgets::keycap(ui, "Tab");
                    ui.add_space(theme::S6);
                    widgets::dot(ui, theme::GOOD);
                    ui.label("Running · 12:34");
                });
            });
        });
    }
}
