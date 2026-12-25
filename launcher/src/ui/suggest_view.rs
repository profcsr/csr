//! The "Suggestions for this PC" part of the preset card: rows from the
//! rule table, each with what was found, what it changes, a tag and two
//! buttons. Text wraps; nothing applies by itself.

use eframe::egui::{self, Ui};

use super::theme::{self, Tone};
use super::widgets;
use crate::config::suggest::{Rule, Tag};
use crate::i18n::{tr, trf};
use crate::system::Hardware;

/// Rows shown before "Show all".
const FIRST: usize = 4;
/// Below this width the tag and buttons go under the text.
const STACK_BELOW: f32 = 620.0;

/// What the player clicked.
#[derive(Default)]
pub struct Clicked {
    pub turn_on: Option<&'static Rule>,
    pub hide: Option<&'static str>,
}

fn tone(t: Tag) -> Tone {
    match t {
        Tag::Safe => Tone::Good,
        Tag::Experimental => Tone::Warn,
        Tag::ChangesPicture => Tone::Neutral,
    }
}

pub fn section(
    ui: &mut Ui,
    rows: &[&'static Rule],
    hw: &Hardware,
    all: &mut bool,
    enabled: bool,
) -> Clicked {
    let mut out = Clicked::default();
    ui.add_space(theme::S2);
    widgets::divider(ui);
    ui.add_space(theme::S2);
    widgets::eyebrow(ui, tr("sug.title"));
    if rows.is_empty() {
        widgets::small_weak(ui, tr("sug.none"));
        return out;
    }
    let shown = if *all {
        rows.len()
    } else {
        rows.len().min(FIRST)
    };
    for (i, r) in rows.iter().take(shown).enumerate() {
        if i > 0 {
            widgets::divider(ui);
        }
        ui.add_space(theme::S1);
        row(ui, r, hw, enabled, &mut out);
        ui.add_space(theme::S1);
    }
    if rows.len() > FIRST {
        let text = if *all {
            tr("sug.fewer").to_string()
        } else {
            trf("sug.all", &[("n", &rows.len().to_string())])
        };
        if widgets::ghost(ui, &text, true).clicked() {
            *all = !*all;
        }
    }
    out
}

fn row(ui: &mut Ui, r: &'static Rule, hw: &Hardware, enabled: bool, out: &mut Clicked) {
    let text = |ui: &mut Ui| {
        ui.spacing_mut().item_spacing.y = theme::S1;
        let (key, args) = r.fact_text(hw);
        let args: Vec<(&str, &str)> = args.iter().map(|(k, v)| (*k, v.as_str())).collect();
        ui.add(
            egui::Label::new(
                egui::RichText::new(trf(key, &args))
                    .font(theme::medium(theme::T_BODY))
                    .color(theme::TEXT),
            )
            .wrap(),
        );
        widgets::weak(ui, tr(&r.text_key()));
        if r.experimental() {
            widgets::small_weak(ui, tr("sug.warn"));
        }
        if r.keyed() {
            widgets::small_weak(ui, tr("sug.keyed"));
        }
    };
    if ui.available_width() < STACK_BELOW {
        text(ui);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::Vec2::new(theme::S2, theme::S2);
            for t in r.tags {
                widgets::badge(ui, tr(t.key()), tone(*t));
            }
        });
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = theme::S2;
            if widgets::secondary(ui, tr("sug.turn_on"), enabled).clicked() {
                out.turn_on = Some(r);
            }
            if widgets::ghost(ui, tr("sug.not_now"), true).clicked() {
                out.hide = Some(r.id);
            }
        });
    } else {
        let controls = |ui: &mut Ui| {
            // Right to left: the buttons first.
            if widgets::secondary(ui, tr("sug.turn_on"), enabled).clicked() {
                out.turn_on = Some(r);
            }
            if widgets::ghost(ui, tr("sug.not_now"), true).clicked() {
                out.hide = Some(r.id);
            }
            for t in r.tags.iter().rev() {
                widgets::badge(ui, tr(t.key()), tone(*t));
            }
        };
        widgets::split_row(ui, ("sug", r.id), 0.0, 320.0, text, controls);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::suggest::RULES;

    #[test]
    fn rows_stay_inside_the_card_at_any_width() {
        let ctx = egui::Context::default();
        theme::install_fonts(&ctx);
        theme::install_style(&ctx);
        ctx.run_ui(Default::default(), |_| {})
            .textures_delta
            .clear();
        let hw = Hardware::default();
        let rows: Vec<&'static Rule> = RULES.iter().collect();
        for width in [360.0, 620.0, 700.0, 1100.0] {
            let mut used = 0.0;
            let mut out = ctx.run_ui(Default::default(), |ui| {
                ui.scope(|ui| {
                    ui.set_max_width(width);
                    let mut all = true;
                    section(ui, &rows, &hw, &mut all, true);
                    used = ui.min_rect().width();
                });
            });
            out.textures_delta.clear();
            assert!(used <= width + 0.5, "{used} > {width}");
        }
    }
}
